use std::path::{Path, PathBuf};

use crate::buffer::{Buffer, BufferId};
use crate::editor::{Editor, PrefixArg};
use crate::keymap::{self, ALL_COMMANDS, CommandId, Key, KeyStroke};
use crate::layout::{self, RowSpan};
use crate::minibuffer::{self, MinibufferMode};
use crate::modes::ModeId;
use crate::search::{BufferMatch, ISearchState, QueryReplaceState, SearchDir};
use crate::window::SplitDir;

pub fn execute(ed: &mut Editor, cmd: CommandId, arg: Option<PrefixArg>) {
    let raw_count = arg.map(PrefixArg::count).unwrap_or(1);
    let count = raw_count.unsigned_abs() as usize;

    // Non-undo/redo commands break the undo chain (GNU Emacs semantics).
    if !matches!(cmd, CommandId::Undo | CommandId::Redo) {
        ed.active_buffer_mut().undo.break_undo_chain();
    }

    // Break undo coalescing on non-self-insert commands.
    if !matches!(cmd, CommandId::SelfInsert | CommandId::Undo | CommandId::Redo) {
        ed.active_buffer_mut().undo.push_boundary();
    }

    // Reset recenter cycle unless repeating `C-l`.
    if cmd != CommandId::RecenterTopBottom {
        ed.last_recenter = 0;
    }

    // Reset goal column unless vertical motion.
    if !matches!(cmd, CommandId::NextLine | CommandId::PreviousLine)
        && let Some(w) = ed.windows.find_mut(ed.active_window)
    {
        w.goal_col = None;
    }

    // Delete Selection mode: an active region is replaced by insertion
    // commands, deleted by deletion commands, and killed by kill commands.
    let has_selection = ed.delete_selection_mode
        && !ed.active_buffer().read_only
        && ed
            .active_buffer()
            .active_region()
            .is_some_and(|(lo, hi)| lo < hi);
    if has_selection {
        match cmd {
            CommandId::DeleteChar | CommandId::BackwardDeleteChar => {
                delete_region_if_active(ed);
                ed.last_command = Some(cmd);
                ed.ensure_active_visible();
                return;
            }
            CommandId::KillWord | CommandId::BackwardKillWord | CommandId::KillLine => {
                let append = matches!(
                    ed.last_command,
                    Some(CommandId::KillLine | CommandId::KillWord | CommandId::KillRegion)
                );
                if let Some((lo, hi)) = ed.active_buffer().active_region() {
                    let killed = ed.active_buffer_mut().delete(lo, hi);
                    ed.active_buffer_mut().deactivate_mark();
                    ed.push_kill(killed, append, false);
                }
                ed.last_command = Some(cmd);
                ed.ensure_active_visible();
                return;
            }
            CommandId::Newline | CommandId::NewlineAndIndent | CommandId::Yank => {
                delete_region_if_active(ed);
            }
            _ => {}
        }
    }

    match cmd {
        // --- Motion ---
        CommandId::ForwardChar => {
            let buf = ed.active_buffer_mut();
            for _ in 0..count {
                buf.point = if raw_count < 0 {
                    buf.point.saturating_sub(1)
                } else {
                    (buf.point + 1).min(buf.text.len_chars())
                };
            }
        }
        CommandId::BackwardChar => {
            let buf = ed.active_buffer_mut();
            for _ in 0..count {
                buf.point = if raw_count < 0 {
                    (buf.point + 1).min(buf.text.len_chars())
                } else {
                    buf.point.saturating_sub(1)
                };
            }
        }
        CommandId::NextLine => {
            move_vertical(ed, raw_count as isize);
            if ed.active_buffer().major_mode == ModeId::Dired {
                snap_dired_point_to_filename(ed);
            }
        }
        CommandId::PreviousLine => {
            move_vertical(ed, -(raw_count as isize));
            if ed.active_buffer().major_mode == ModeId::Dired {
                snap_dired_point_to_filename(ed);
            }
        }
        CommandId::BeginningOfLine => {
            let buf = ed.active_buffer_mut();
            let line = buf.text.pos_to_line(buf.point);
            buf.point = buf.text.line_start(line);
        }
        CommandId::EndOfLine => {
            let buf = ed.active_buffer_mut();
            let line = buf.text.pos_to_line(buf.point);
            let (_, end) = buf.text.line_range(line);
            buf.point = end;
        }
        CommandId::ForwardWord => {
            let buf = ed.active_buffer_mut();
            for _ in 0..count {
                buf.point = if raw_count < 0 {
                    crate::buffer::word_start(&buf.text, buf.point)
                } else {
                    crate::buffer::word_end(&buf.text, buf.point)
                };
            }
        }
        CommandId::BackwardWord => {
            let buf = ed.active_buffer_mut();
            for _ in 0..count {
                buf.point = if raw_count < 0 {
                    crate::buffer::word_end(&buf.text, buf.point)
                } else {
                    crate::buffer::word_start(&buf.text, buf.point)
                };
            }
        }
        CommandId::ForwardSexp => move_sexp(ed, raw_count),
        CommandId::BackwardSexp => move_sexp(ed, -raw_count),
        CommandId::BeginningOfBuffer => {
            let buf = ed.active_buffer_mut();
            buf.set_mark(buf.point);
            buf.deactivate_mark();
            buf.point = 0;
        }
        CommandId::EndOfBuffer => {
            let buf = ed.active_buffer_mut();
            buf.set_mark(buf.point);
            buf.deactivate_mark();
            buf.point = buf.text.len_chars();
        }
        CommandId::ScrollUpCommand => {
            let h = ed
                .windows
                .find(ed.active_window)
                .map(|w| w.rect.text_height())
                .unwrap_or(20)
                .saturating_sub(2)
                .max(1);
            let delta = if raw_count < 0 {
                -((h * count) as isize)
            } else {
                (h * count) as isize
            };
            move_vertical(ed, delta);
            ed.recenter_active_window(1);
        }
        CommandId::ScrollDownCommand => {
            let h = ed
                .windows
                .find(ed.active_window)
                .map(|w| w.rect.text_height())
                .unwrap_or(20)
                .saturating_sub(2)
                .max(1);
            let delta = if raw_count < 0 {
                (h * count) as isize
            } else {
                -((h * count) as isize)
            };
            move_vertical(ed, delta);
            ed.recenter_active_window(1);
        }
        CommandId::RecenterTopBottom => {
            let mode = ed.last_recenter;
            ed.last_recenter = (ed.last_recenter + 1) % 3;
            ed.recenter_active_window(mode);
        }
        CommandId::GotoLine => {
            if let Some(PrefixArg::Numeric(n)) = arg {
                goto_line(ed, n.max(1) as usize);
            } else {
                ed.open_minibuffer(MinibufferMode::GotoLine, "Goto line: ", "");
            }
        }
        CommandId::ForwardParagraph => {
            let buf = ed.active_buffer_mut();
            let total = buf.text.line_count();
            let mut line = buf.text.pos_to_line(buf.point);
            while line < total && buf.text.line_text(line).trim().is_empty() {
                line += 1;
            }
            while line < total && !buf.text.line_text(line).trim().is_empty() {
                line += 1;
            }
            buf.point = if line < total {
                buf.text.line_start(line)
            } else {
                buf.text.len_chars()
            };
        }
        CommandId::BackwardParagraph => {
            let buf = ed.active_buffer_mut();
            let mut line = buf.text.pos_to_line(buf.point);
            while line > 0 && buf.text.line_text(line).trim().is_empty() {
                line -= 1;
            }
            while line > 0 && !buf.text.line_text(line - 1).trim().is_empty() {
                line -= 1;
            }
            buf.point = buf.text.line_start(line);
        }

        // --- Editing ---
        CommandId::Newline => {
            if check_ro(ed) {
                return;
            }
            if raw_count <= 0 {
                return;
            }
            let s = "\n".repeat(count);
            ed.active_buffer_mut().insert_at_point(&s, false);
            ed.active_buffer_mut().deactivate_mark();
        }
        CommandId::NewlineAndIndent => {
            if check_ro(ed) {
                return;
            }
            if raw_count <= 0 {
                return;
            }
            let (mode, line, point_in_line, tab_width, indent_tabs_mode) = {
                let buf = ed.active_buffer_mut();
                let line_idx = buf.text.pos_to_line(buf.point);
                let (line_start, line_end) = buf.text.line_range(line_idx);
                let line = buf.text.slice(line_start, line_end);
                let point_in_line = buf
                    .point
                    .saturating_sub(line_start)
                    .min(line_end.saturating_sub(line_start));
                (
                    buf.major_mode,
                    line,
                    point_in_line,
                    buf.tab_width,
                    buf.indent_tabs_mode,
                )
            };
            let indent = crate::indent::indentation_for_newline(
                mode,
                &line,
                point_in_line,
                tab_width,
                indent_tabs_mode,
            );
            let mut s = "\n".repeat(count);
            s.push_str(&indent);
            let buf = ed.active_buffer_mut();
            buf.insert_at_point(&s, false);
            buf.deactivate_mark();
            ed.ensure_active_visible();
        }
        CommandId::CompletionAtPoint => {
            crate::completion::completion_at_point(ed);
        }
        CommandId::OpenLine => {
            if check_ro(ed) {
                return;
            }
            if raw_count <= 0 {
                return;
            }
            let pt = ed.active_buffer().point;
            let s = "\n".repeat(count);
            ed.active_buffer_mut().insert(pt, &s, false);
        }
        CommandId::DeleteChar => {
            if check_ro(ed) {
                return;
            }
            let buf = ed.active_buffer_mut();
            if raw_count < 0 {
                let end = buf.point;
                let mut start = end;
                for _ in 0..count {
                    start = start.saturating_sub(1);
                }
                buf.delete(start, end);
            } else {
                let start = buf.point;
                let mut end = start;
                for _ in 0..count {
                    end = (end + 1).min(buf.text.len_chars());
                }
                buf.delete(start, end);
            }
            buf.deactivate_mark();
        }
        CommandId::BackwardDeleteChar => {
            if check_ro(ed) {
                return;
            }
            let buf = ed.active_buffer_mut();
            if raw_count < 0 {
                let start = buf.point;
                let mut end = start;
                for _ in 0..count {
                    end = (end + 1).min(buf.text.len_chars());
                }
                buf.delete(start, end);
            } else {
                let end = buf.point;
                let mut start = end;
                for _ in 0..count {
                    start = start.saturating_sub(1);
                }
                buf.delete(start, end);
            }
            buf.deactivate_mark();
        }
        CommandId::KillWord => {
            if check_ro(ed) {
                return;
            }
            if raw_count < 0 {
                execute(
                    ed,
                    CommandId::BackwardKillWord,
                    Some(PrefixArg::Numeric(-raw_count)),
                );
                return;
            }
            let append = matches!(
                ed.last_command,
                Some(CommandId::KillLine | CommandId::KillWord | CommandId::KillRegion)
            );
            let buf = ed.active_buffer_mut();
            let start = buf.point;
            let mut end = start;
            for _ in 0..count {
                end = crate::buffer::word_end(&buf.text, end);
            }
            let killed = buf.delete(start, end);
            ed.push_kill(killed, append, false);
        }
        CommandId::BackwardKillWord => {
            if check_ro(ed) {
                return;
            }
            if raw_count < 0 {
                execute(
                    ed,
                    CommandId::KillWord,
                    Some(PrefixArg::Numeric(-raw_count)),
                );
                return;
            }
            let prepend = matches!(ed.last_command, Some(CommandId::BackwardKillWord));
            let buf = ed.active_buffer_mut();
            let end = buf.point;
            let mut start = end;
            for _ in 0..count {
                start = crate::buffer::word_start(&buf.text, start);
            }
            let killed = buf.delete(start, end);
            ed.push_kill(killed, false, prepend);
        }
        CommandId::KillLine => {
            if check_ro(ed) {
                return;
            }
            let append = matches!(
                ed.last_command,
                Some(CommandId::KillLine | CommandId::KillWord | CommandId::KillRegion)
            );
            let buf = ed.active_buffer_mut();
            let start = buf.point;
            let line = buf.text.pos_to_line(start);
            let (_, line_end) = buf.text.line_range(line);
            let (_, line_end_nl) = buf.text.line_range_with_nl(line);
            let end = if start == line_end {
                line_end_nl
            } else {
                line_end
            };
            let killed = buf.delete(start, end);
            ed.push_kill(killed, append, false);
        }
        CommandId::TransposeChars => {
            if check_ro(ed) {
                return;
            }
            let buf = ed.active_buffer_mut();
            let len = buf.text.len_chars();
            if len < 2 {
                return;
            }
            let p = if buf.point == len {
                buf.point.saturating_sub(1)
            } else {
                buf.point
            };
            if p == 0 {
                return;
            }
            let prev = p.saturating_sub(1);
            let next = (p + 1).min(buf.text.len_chars());
            let a = buf.text.slice(prev, p);
            let b = buf.text.slice(p, next);
            buf.delete(prev, next);
            buf.insert(prev, &format!("{b}{a}"), false);
            buf.point = next.min(buf.text.len_chars());
        }
        CommandId::TransposeWords => {
            if check_ro(ed) {
                return;
            }
            let buf = ed.active_buffer_mut();
            let w2_end = crate::buffer::word_end(&buf.text, buf.point);
            let w2_start = crate::buffer::word_start(&buf.text, w2_end);
            let w1_start = crate::buffer::word_start(&buf.text, w2_start);
            let w1_end = crate::buffer::word_end(&buf.text, w1_start);
            if w1_end <= w2_start && w1_start < w1_end && w2_start < w2_end {
                let w1 = buf.text.slice(w1_start, w1_end);
                let mid = buf.text.slice(w1_end, w2_start);
                let w2 = buf.text.slice(w2_start, w2_end);
                buf.delete(w1_start, w2_end);
                buf.insert(w1_start, &format!("{w2}{mid}{w1}"), false);
                buf.point = w2_end.min(buf.text.len_chars());
            }
        }
        CommandId::UpcaseWord => transform_word(ed, WordCase::Upper),
        CommandId::DowncaseWord => transform_word(ed, WordCase::Lower),
        CommandId::CapitalizeWord => transform_word(ed, WordCase::Capitalize),
        CommandId::QuotedInsert => {
            ed.awaiting_quoted_insert = true;
            ed.echo_msg = Some("C-q-".to_string());
            return;
        }
        CommandId::DeleteHorizontalSpace => {
            if check_ro(ed) {
                return;
            }
            let (s, e) = horiz_ws_bounds(ed.active_buffer());
            ed.active_buffer_mut().delete(s, e);
        }
        CommandId::JustOneSpace => {
            if check_ro(ed) {
                return;
            }
            let (s, e) = horiz_ws_bounds(ed.active_buffer());
            let buf = ed.active_buffer_mut();
            buf.delete(s, e);
            buf.insert(s, " ", false);
            buf.point = s + 1;
        }
        CommandId::FillParagraph => {
            if check_ro(ed) {
                return;
            }
            fill_paragraph(ed);
        }
        CommandId::DuplicateLine => {
            if check_ro(ed) {
                return;
            }
            let buf = ed.active_buffer_mut();
            for _ in 0..count {
                let line = buf.text.pos_to_line(buf.point);
                let (ls, le) = buf.text.line_range(line);
                let (_, le_nl) = buf.text.line_range_with_nl(line);
                let text = buf.text.slice(ls, le);
                let col_off = buf.point - ls;
                let (insert_at, payload, new_start) = if le_nl > le {
                    (le_nl, format!("{text}\n"), le_nl)
                } else {
                    (le_nl, format!("\n{text}"), le_nl + 1)
                };
                buf.insert(insert_at, &payload, false);
                buf.point = (new_start + col_off).min(buf.text.len_chars());
            }
        }
        CommandId::MoveLineUp => {
            move_current_line(ed, false, count);
        }
        CommandId::MoveLineDown => {
            move_current_line(ed, true, count);
        }
        CommandId::CommentDwiM => {
            comment_dwim(ed);
        }
        CommandId::SetCommentPrefix => {
            ed.open_minibuffer(MinibufferMode::CommentPrefix, "Comment prefix: ", "");
        }
        CommandId::InsertSnippet => {
            ed.open_minibuffer(MinibufferMode::InsertSnippet, "Insert snippet: ", "");
        }
        CommandId::IndentForTab => {
            if check_ro(ed) {
                return;
            }
            let can_expand = arg.is_none()
                && raw_count == 1
                && ed.active_buffer().active_region().is_none();
            if can_expand {
                let mode = ed.active_buffer().major_mode;
                let snippets = ed.snippets.clone();
                if crate::snippet::expand_trigger(ed.active_buffer_mut(), mode, &snippets) {
                    ed.ensure_active_visible();
                    return;
                }
            }
            if indent_for_tab(ed) {
                ed.ensure_active_visible();
                return;
            }
            let buf = ed.active_buffer_mut();
            if buf.indent_tabs_mode {
                buf.insert_at_point("\t", false);
            } else {
                let (_, col) = buf.text.pos_to_line_col(buf.point);
                let tw = buf.tab_width.max(1);
                let spaces = tw - (col % tw);
                buf.insert_at_point(&" ".repeat(spaces), false);
            }
        }

        // --- Region & Kill Ring ---
        CommandId::SetMark => {
            let pt = ed.active_buffer().point;
            ed.active_buffer_mut().set_mark(pt);
            ed.message("Mark set");
        }
        CommandId::MarkSexp => {
            mark_sexp(ed, raw_count);
        }
        CommandId::ExchangePointAndMark => {
            let buf = ed.active_buffer_mut();
            if let Some(m) = buf.mark {
                let old_pt = buf.point;
                buf.point = m.min(buf.text.len_chars());
                buf.mark = Some(old_pt);
                buf.mark_active = true;
            } else {
                ed.message("No mark set in this buffer");
            }
        }
        CommandId::MarkWholeBuffer => {
            let buf = ed.active_buffer_mut();
            buf.mark = Some(buf.text.len_chars());
            buf.mark_active = true;
            buf.point = 0;
        }
        CommandId::KillRegion => {
            if check_ro(ed) {
                return;
            }
            let Some((lo, hi)) = ed.active_buffer().region_bounds() else {
                ed.message("The mark is not set now, so there is no region");
                return;
            };
            let append = matches!(
                ed.last_command,
                Some(CommandId::KillLine | CommandId::KillWord | CommandId::KillRegion)
            );
            let killed = ed.active_buffer_mut().delete(lo, hi);
            ed.active_buffer_mut().deactivate_mark();
            ed.push_kill(killed, append, false);
        }
        CommandId::CopyRegionAsKill => {
            let Some((lo, hi)) = ed.active_buffer().region_bounds() else {
                ed.message("The mark is not set now, so there is no region");
                return;
            };
            let text = ed.active_buffer().text.slice(lo, hi);
            ed.active_buffer_mut().deactivate_mark();
            ed.push_kill(text, false, false);
        }
        CommandId::Yank => {
            if check_ro(ed) {
                return;
            }
            // Smart clipboard integration: if another application changed the
            // clipboard since our last kill/yank, import it as the newest kill.
            if let Some(clip) = ed.clipboard.paste()
                && !clip.is_empty()
                && ed.clipboard_last.as_deref() != Some(clip.as_str())
            {
                ed.clipboard_last = Some(clip.clone());
                ed.kill_ring.push(clip, false, false);
            }
            let Some(text) = ed.kill_ring.yank().map(str::to_string) else {
                ed.message("Kill ring is empty");
                return;
            };
            let buf = ed.active_buffer_mut();
            let start = buf.point;
            buf.insert_at_point(&text, false);
            // Mark the start of the yanked text after insertion (insertion
            // would otherwise shift a mark placed at the insertion point).
            buf.set_mark(start);
            buf.deactivate_mark();
        }
        CommandId::YankPop => {
            if check_ro(ed) {
                return;
            }
            if !matches!(ed.last_command, Some(CommandId::Yank | CommandId::YankPop)) {
                if ed.kill_ring.is_empty() {
                    ed.message("Kill ring is empty");
                    return;
                }
                ed.open_minibuffer(MinibufferMode::YankHistory, "Yank from kill-ring: ", "");
                return;
            }
            let Some(text) = ed.kill_ring.yank_pop().map(str::to_string) else {
                return;
            };
            let Some((lo, hi)) = ed.active_buffer().region_bounds() else {
                return;
            };
            let buf = ed.active_buffer_mut();
            buf.delete(lo, hi);
            buf.point = lo;
            buf.insert_at_point(&text, false);
            buf.mark = Some(lo);
            buf.deactivate_mark();
        }

        // --- Undo ---
        CommandId::Undo => {
            if check_ro(ed) {
                return;
            }
            if ed.active_buffer_mut().undo() {
                ed.message("Undo!");
            } else {
                ed.message("No further undo information");
            }
        }
        CommandId::Redo => {
            if check_ro(ed) {
                return;
            }
            if ed.active_buffer_mut().redo() {
                ed.message("Redo!");
            } else {
                ed.message("No further redo information");
            }
        }

        // --- Files & Buffers ---
        CommandId::FindFile => {
            let initial = dir_with_slash(&ed.active_buffer_dir());
            ed.open_minibuffer(MinibufferMode::FindFile, "Find file: ", &initial);
        }
        CommandId::FindFileAtPoint => {
            find_file_at_point(ed);
        }
        CommandId::SaveBuffer => {
            if ed.active_buffer().major_mode == ModeId::Wdired {
                execute(ed, CommandId::WdiredFinishEdit, None);
                return;
            }
            if ed.active_buffer().path.is_none() {
                ed.open_minibuffer(MinibufferMode::WriteFile, "File to save in: ", "");
                return;
            }
            if ed.whitespace_mode {
                ed.active_buffer_mut().delete_trailing_whitespace();
            }
            match ed.active_buffer_mut().save() {
                Ok(bytes) => {
                    let name = ed
                        .active_buffer()
                        .path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_default();
                    ed.message(format!("Wrote {name} ({bytes} bytes)"));
                }
                Err(e) => ed.message(format!("Save failed: {e}")),
            }
        }
        CommandId::WriteFile => {
            let initial = ed
                .active_buffer()
                .path
                .as_ref()
                .map(|p| p.display().to_string())
                .unwrap_or_default();
            ed.open_minibuffer(MinibufferMode::WriteFile, "Write file: ", &initial);
        }
        CommandId::SaveSomeBuffers => {
            let mut saved = 0usize;
            let trim = ed.whitespace_mode;
            for b in &mut ed.buffers {
                if !b.modified || b.path.is_none() || b.read_only {
                    continue;
                }
                if trim {
                    b.delete_trailing_whitespace();
                }
                if b.save().is_ok() {
                    saved += 1;
                }
            }
            ed.message(format!("Saved {saved} buffer(s)"));
        }
        CommandId::RevertBuffer => {
            if ed.active_buffer().major_mode == ModeId::Wdired {
                ed.message("Cannot revert during wdired editing; abort or commit first");
            } else if ed.active_buffer().dired.is_some() {
                dired_refresh_buffer(ed);
                ed.message("Reverted from disk");
            } else if ed.active_buffer().path.is_none() {
                ed.message("Buffer has no file");
            } else {
                match ed.active_buffer_mut().revert_from_disk() {
                    Ok(()) => {
                        ed.message("Reverted from disk");
                        ed.ensure_active_visible();
                    }
                    Err(e) => ed.message(format!("Revert failed: {e}")),
                }
            }
        }
        CommandId::SwitchToBuffer => {
            ed.open_minibuffer(MinibufferMode::SwitchBuffer, "Switch to buffer: ", "");
        }
        CommandId::KillBuffer => {
            let cur_name = ed.active_buffer().name.clone();
            ed.open_minibuffer(
                MinibufferMode::KillBuffer,
                format!("Kill buffer (default {cur_name}): "),
                "",
            );
        }
        CommandId::ListBuffers => {
            let mut out = String::from("CRM  Buffer                Size  Mode           File\n");
            out.push_str("---  ------                ----  ----           ----\n");
            for b in &ed.buffers {
                let cur = if b.id == ed.active_buffer_id() { '.' } else { ' ' };
                let ro = if b.read_only { '%' } else { ' ' };
                let mod_c = if b.modified { '*' } else { ' ' };
                let file = b
                    .path
                    .as_ref()
                    .map(|p| p.display().to_string())
                    .unwrap_or_default();
                out.push_str(&format!(
                    "{cur}{ro}{mod_c}  {:<20} {:>5}  {:<14} {file}\n",
                    b.name,
                    b.text.len_chars(),
                    b.major_mode.name()
                ));
            }
            ed.show_special_buffer("*Buffer List*", ModeId::BufferList, &out);
        }
        CommandId::ReadOnlyMode => {
            let mode = ed.active_buffer().major_mode;
            if mode == ModeId::Dired {
                execute(ed, CommandId::WdiredChangeToWdiredMode, None);
                return;
            }
            if mode == ModeId::Wdired {
                execute(ed, CommandId::WdiredAbortChanges, None);
                return;
            }
            let ro = !ed.active_buffer().read_only;
            ed.active_buffer_mut().read_only = ro;
            ed.message(if ro {
                "Read-Only mode enabled"
            } else {
                "Read-Only mode disabled"
            });
        }
        CommandId::InsertFile => {
            ed.open_minibuffer(MinibufferMode::InsertFile, "Insert file: ", "");
        }

        // --- Windows ---
        CommandId::SplitWindowBelow => {
            ed.split_active_window(SplitDir::Horizontal);
        }
        CommandId::SplitWindowRight => {
            ed.split_active_window(SplitDir::Vertical);
        }
        CommandId::DeleteWindow => {
            let deleted = ed
                .windows
                .find(ed.active_window)
                .map(|w| (w.buffer_id, w.point_pin, w.top_pin));
            if let Some(next_id) = ed.windows.delete(ed.active_window) {
                if let Some((buf_id, point_pin, top_pin)) = deleted
                    && let Some(buf) = ed.buffers.iter_mut().find(|b| b.id == buf_id)
                {
                    buf.release_pin(point_pin);
                    buf.release_pin(top_pin);
                }
                ed.active_window = next_id;
                ed.restore_active_point_from_window();
                ed.note_active_buffer();
                ed.layout();
            } else {
                ed.message("Attempt to delete sole ordinary window");
            }
        }
        CommandId::DeleteOtherWindows => {
            if let Some(w) = ed.windows.find(ed.active_window).cloned() {
                let pt = ed.active_buffer().point;
                if let Some(buf) = ed.buffers.iter_mut().find(|b| b.id == w.buffer_id) {
                    buf.set_pin(w.point_pin, pt);
                }
                let mut other_pins = Vec::new();
                {
                    let mut leaves = Vec::new();
                    ed.windows.collect_leaves(&mut leaves);
                    for leaf in leaves {
                        if leaf.id != ed.active_window {
                            other_pins.push((leaf.buffer_id, leaf.point_pin, leaf.top_pin));
                        }
                    }
                }
                for (buf_id, point_pin, top_pin) in other_pins {
                    if let Some(buf) = ed.buffers.iter_mut().find(|b| b.id == buf_id) {
                        buf.release_pin(point_pin);
                        buf.release_pin(top_pin);
                    }
                }
                ed.windows = crate::window::WindowNode::single(w);
                ed.layout();
            }
        }
        CommandId::OtherWindow => {
            let mut ids = Vec::new();
            ed.windows.collect_ids(&mut ids);
            if ids.len() > 1
                && let Some(pos) = ids.iter().position(|&id| id == ed.active_window)
            {
                let step = raw_count.rem_euclid(ids.len() as i64) as usize;
                let next = ids[(pos + step) % ids.len()];
                ed.select_window(next);
            }
        }
        CommandId::EnlargeWindow => {
            ed.windows.resize(ed.active_window, SplitDir::Horizontal, 0.05);
            ed.layout();
        }
        CommandId::EnlargeWindowHorizontally => {
            ed.windows.resize(ed.active_window, SplitDir::Vertical, 0.05);
            ed.layout();
        }
        CommandId::ShrinkWindowHorizontally => {
            ed.windows.resize(ed.active_window, SplitDir::Vertical, -0.05);
            ed.layout();
        }
        CommandId::BalanceWindows => {
            ed.windows.balance();
            ed.layout();
        }

        // --- Search & Replace ---
        CommandId::ISearchForward => start_isearch(ed, SearchDir::Forward, false),
        CommandId::ISearchBackward => start_isearch(ed, SearchDir::Backward, false),
        CommandId::ISearchForwardRegexp => start_isearch(ed, SearchDir::Forward, true),
        CommandId::ISearchBackwardRegexp => start_isearch(ed, SearchDir::Backward, true),
        CommandId::QueryReplace => {
            if check_ro(ed) {
                return;
            }
            let region = ed
                .active_buffer()
                .active_region()
                .filter(|&(lo, hi)| hi > lo);
            if region.is_some() {
                ed.active_buffer_mut().deactivate_mark();
            }
            let init_prompt = if region.is_some() {
                "Query replace in region: "
            } else {
                "Query replace: "
            };
            let mut mb =
                crate::minibuffer::Minibuffer::new(MinibufferMode::QueryReplaceSearch, init_prompt, "");
            mb.extra = Some(encode_qr_extra(false, region, None));
            ed.minibuffer = Some(mb);
            refresh_minibuffer_completions(ed);
        }
        CommandId::QueryReplaceRegexp => {
            if check_ro(ed) {
                return;
            }
            let region = ed
                .active_buffer()
                .active_region()
                .filter(|&(lo, hi)| hi > lo);
            if region.is_some() {
                ed.active_buffer_mut().deactivate_mark();
            }
            let init_prompt = if region.is_some() {
                "Query replace regexp in region: "
            } else {
                "Query replace regexp: "
            };
            let mut mb =
                crate::minibuffer::Minibuffer::new(MinibufferMode::QueryReplaceSearch, init_prompt, "");
            mb.extra = Some(encode_qr_extra(true, region, None));
            ed.minibuffer = Some(mb);
            refresh_minibuffer_completions(ed);
        }

        // --- Help & Meta ---
        CommandId::ExecuteExtendedCommand => {
            ed.open_minibuffer(MinibufferMode::ExecuteExtended, "M-x ", "");
        }
        CommandId::DescribeKey => {
            ed.awaiting_describe_key = true;
            ed.pending_keys.clear();
            ed.echo_msg = Some("Describe key: ".to_string());
            return;
        }
        CommandId::DescribeCommand => {
            ed.open_minibuffer(MinibufferMode::DescribeCommand, "Describe command: ", "");
        }
        CommandId::LoadTheme => {
            ed.open_minibuffer(MinibufferMode::SelectTheme, "Load theme: ", "");
        }
        CommandId::DescribeBindings => {
            let mut out = String::from("Global Bindings:\nkey             binding\n---             -------\n");
            for (seq, cid) in ed.global_keymap.collect_bindings() {
                let name = keymap::command_spec(cid).map(|s| s.name).unwrap_or("?");
                out.push_str(&format!("{seq:<15} {name}\n"));
            }
            ed.show_special_buffer("*Help*", ModeId::Help, &out);
        }
        CommandId::DescribeMode => {
            let mode = ed.active_buffer().major_mode;
            let text = format!("{} mode\n\n{}\n", mode.name(), mode.doc());
            ed.show_special_buffer("*Help*", ModeId::Help, &text);
        }

        // --- Control & Macros ---
        CommandId::KeyboardQuit => {
            ed.handle_quit();
            return;
        }
        CommandId::UniversalArgument => {
            let next = match arg.or(ed.prefix_arg) {
                Some(PrefixArg::Universal(p)) => PrefixArg::Universal(p.saturating_add(1)),
                Some(PrefixArg::Numeric(n)) => PrefixArg::Numeric(n.saturating_mul(4)),
                Some(PrefixArg::Negative) => PrefixArg::Negative,
                None => PrefixArg::Universal(1),
            };
            ed.prefix_arg = Some(next);
            ed.prefix_building = true;
            ed.echo_msg = Some(format!("C-u ({})", next.count()));
            return;
        }
        CommandId::SaveBuffersKillTerminal => {
            let dirty = ed.buffers.iter().any(|b| b.modified && b.path.is_some());
            if dirty {
                ed.open_minibuffer(
                    MinibufferMode::YesNoQuit,
                    "Modified buffers exist; exit anyway? (yes/no) ",
                    "",
                );
            } else {
                ed.quit = true;
            }
        }
        CommandId::SuspendFrame => {
            ed.suspend = true;
        }
        CommandId::StartKbdMacro => {
            ed.macro_recording = Some(Vec::new());
            ed.message("Defining kbd macro...");
        }
        CommandId::EndKbdMacro => {
            if let Some(mut rec) = ed.macro_recording.take() {
                // Strip the trailing `C-x )` that stopped recording.
                if rec.len() >= 2 {
                    rec.truncate(rec.len() - 2);
                }
                ed.last_macro = rec;
                ed.message("Keyboard macro defined");
            } else {
                ed.message("Not defining kbd macro");
            }
        }
        CommandId::CallLastKbdMacro => {
            if ed.last_macro.is_empty() {
                ed.message("No kbd macro has been defined");
                return;
            }
            let seq = ed.last_macro.clone();
            ed.replaying_macro = true;
            for _ in 0..count {
                for k in &seq {
                    ed.handle_key(*k);
                }
            }
            ed.replaying_macro = false;
        }
        CommandId::ToggleLineNumbers => {
            ed.show_line_numbers = !ed.show_line_numbers;
            ed.message(if ed.show_line_numbers {
                "Line numbers enabled"
            } else {
                "Line numbers disabled"
            });
        }
        CommandId::DeleteSelectionMode => {
            ed.delete_selection_mode = !ed.delete_selection_mode;
            ed.message(if ed.delete_selection_mode {
                "Delete-Selection mode enabled"
            } else {
                "Delete-Selection mode disabled"
            });
        }
        CommandId::WhitespaceMode => {
            ed.whitespace_mode = !ed.whitespace_mode;
            ed.message(if ed.whitespace_mode {
                "Whitespace mode enabled"
            } else {
                "Whitespace mode disabled"
            });
        }
        CommandId::DeleteTrailingWhitespace => {
            if check_ro(ed) {
                return;
            }
            let removed = ed.active_buffer_mut().delete_trailing_whitespace();
            if removed == 0 {
                ed.message("No trailing whitespace");
            } else {
                ed.message(format!("Deleted {removed} trailing whitespace char(s)"));
            }
        }
        CommandId::ToggleTruncateLines => {
            ed.truncate_lines = !ed.truncate_lines;
            ed.message(if ed.truncate_lines {
                "Truncate lines enabled"
            } else {
                "Truncate lines disabled"
            });
        }
        CommandId::DiredNextLine => dired_move_line(ed, 1),
        CommandId::DiredPreviousLine => dired_move_line(ed, -1),
        CommandId::DiredUpDirectory => dired_up_directory(ed),
        CommandId::DiredFindFile | CommandId::DiredViewFile => dired_open_current(ed),
        CommandId::DiredDisplayFile => dired_open_other(ed),
        CommandId::DiredMark => {
            dired_set_mark_and_move(ed, crate::dired::EntryMark::Marked, 1);
        }
        CommandId::DiredUnmark => {
            dired_set_mark_and_move(ed, crate::dired::EntryMark::None, 1);
        }
        CommandId::DiredBackwardUnmark => {
            dired_set_mark_and_move(ed, crate::dired::EntryMark::None, -1);
        }
        CommandId::DiredFlagDelete => {
            dired_set_mark_and_move(ed, crate::dired::EntryMark::Deleted, 1);
        }
        CommandId::DiredUnmarkAll => dired_unmark_all(ed),
        CommandId::DiredToggleMarks => dired_toggle_marks(ed),
        CommandId::DiredFlaggedDelete => dired_delete_prompt(ed, true),
        CommandId::DiredDelete => dired_delete_prompt(ed, false),
        CommandId::DiredRename => dired_rename_prompt(ed),
        CommandId::DiredCopy => dired_copy_prompt(ed),
        CommandId::DiredCreateDirectory => {
            ed.open_minibuffer(MinibufferMode::DiredCreateDir, "Create directory: ", "");
        }
        CommandId::DiredChmod => dired_chmod_prompt(ed),
        CommandId::DiredSort => dired_sort_next(ed),
        CommandId::DiredToggleDotfiles => dired_toggle_dotfiles(ed),
        CommandId::DiredRefresh => {
            dired_refresh_buffer(ed);
            ed.message("Refreshed");
        }
        CommandId::DiredCopyName => dired_copy_name(ed),
        CommandId::DiredQuit => dired_quit(ed),
        CommandId::CompilationGotoError => compilation_goto_error(ed),
        CommandId::CompilationNextErrorInBuffer => move_to_compilation_error_in_buffer(ed, 1),
        CommandId::CompilationPreviousErrorInBuffer => {
            move_to_compilation_error_in_buffer(ed, -1);
        }
        CommandId::CompilationQuit => compilation_quit(ed),
        CommandId::BufferListOpen => buffer_list_open(ed),
        CommandId::BufferListKill => buffer_list_kill(ed),
        CommandId::BufferListQuit => buffer_list_quit(ed),
        CommandId::Dired => {
            let initial = dir_with_slash(&ed.active_buffer_dir());
            ed.open_minibuffer(MinibufferMode::DiredDir, "Dired (directory): ", &initial);
        }
        CommandId::DiredJump => {
            let (dir, target_name) = if let Some(dired) = ed.active_buffer().dired.as_ref() {
                let parent = dired
                    .dir
                    .parent()
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| dired.dir.clone());
                let name = dired
                    .dir
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_string());
                (parent, name)
            } else if let Some(path) = ed.active_buffer().path.clone() {
                let parent = path
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .map(|p| p.to_path_buf())
                    .unwrap_or_else(|| std::path::PathBuf::from("."));
                let name = path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_string());
                (parent, name)
            } else {
                (std::path::PathBuf::from("."), None)
            };
            if let Err(e) = ed.dired_jump_to_entry(&dir, target_name.as_deref()) {
                ed.message(e);
            }
        }
        CommandId::DiredDwimTarget => {
            ed.dired_dwim_target = !ed.dired_dwim_target;
            ed.message(if ed.dired_dwim_target {
                "Dired dwim target enabled"
            } else {
                "Dired dwim target disabled"
            });
        }
        CommandId::WdiredChangeToWdiredMode => {
            enter_wdired(ed);
        }
        CommandId::WdiredFinishEdit => {
            finish_wdired(ed);
        }
        CommandId::WdiredAbortChanges => {
            abort_wdired(ed);
        }
        CommandId::ShellCommand => {
            ed.open_minibuffer(MinibufferMode::ShellCommand, "Shell command: ", "");
            if let Some(m) = ed.minibuffer.as_mut()
                && arg.is_some()
            {
                m.extra = Some("insert".to_string());
            }
        }
        CommandId::AsyncShellCommand => {
            ed.open_minibuffer(MinibufferMode::AsyncShellCommand, "Async shell command: ", "");
        }
        CommandId::DiredShellCommand => open_dired_shell_prompt(ed, false),
        CommandId::DiredAsyncShellCommand => open_dired_shell_prompt(ed, true),
        CommandId::JoinLine => join_line(ed),
        CommandId::GenerateTags => generate_tags(ed),
        CommandId::VisitTagsTable => {
            let initial = "TAGS";
            ed.open_minibuffer(MinibufferMode::VisitTagsTable, "Visit tags table: ", initial);
        }
        CommandId::FindTag => {
            let symbol = tag_symbol_at_point(ed);
            ed.open_minibuffer(MinibufferMode::FindTag, "Find tag: ", &symbol);
        }
        CommandId::PopTagMark => pop_tag_mark(ed),
        CommandId::Compile => {
            let default_cmd = ed
                .compilation
                .as_ref()
                .map(|c| c.command.clone())
                .unwrap_or_else(|| "cargo build".to_string());
            ed.open_minibuffer(MinibufferMode::CompileCommand, "Compile command: ", &default_cmd);
        }
        CommandId::GrepFind => {
            // Show the full rg invocation so flags can be edited easily; put
            // point between the two quotes ready for a pattern.
            let initial = crate::compile::grep_find_command("");
            ed.open_minibuffer(MinibufferMode::GrepFind, "Grep find: ", &initial);
            if let Some(m) = ed.minibuffer.as_mut() {
                m.point = m.input.len_chars().saturating_sub(1);
            }
        }
        CommandId::FdFind => {
            let dir = ed.active_buffer_dir();
            match crate::fd::list_files(&dir) {
                Ok(files) => {
                    let items = files
                        .into_iter()
                        .map(minibuffer::CompletionCandidate::same)
                        .collect();
                    ed.open_minibuffer(MinibufferMode::FdFind, "Find file (fd): ", "");
                    if let Some(m) = ed.minibuffer.as_mut() {
                        m.source_candidates = items;
                        m.base_dir = dir;
                    }
                    refresh_minibuffer_completions(ed);
                }
                Err(e) => ed.message(e),
            }
        }
        CommandId::Recompile => {
            if let Some((cmd, dir, kind)) = ed
                .compilation
                .as_ref()
                .map(|c| (c.command.clone(), c.dir.clone(), c.kind))
            {
                if kind == crate::compile::CompilationKind::AsyncShell {
                    start_compilation_with(ed, &cmd, &dir, kind);
                } else {
                    start_compilation(ed, &cmd, &dir);
                }
            } else {
                execute(ed, CommandId::Compile, None);
            }
        }
        CommandId::NextError => {
            jump_to_compilation_error(ed, 1);
        }
        CommandId::PreviousError => {
            jump_to_compilation_error(ed, -1);
        }
        CommandId::KillCompilation => {
            if let Some(comp) = ed.compilation.as_mut()
                && comp.running
            {
                if let Some(proc) = comp.proc.take() {
                    proc.kill();
                }
                comp.running = false;
                append_compilation_line(ed, "\nCompilation killed\n");
                ed.message("Compilation killed");
            } else {
                ed.message("No compilation process running");
            }
        }
        CommandId::SelfInsert => {}
    }

    ed.last_command = Some(cmd);
    ed.ensure_active_visible();
}

fn find_file_at_point(ed: &mut Editor) {
    let (line_text, offset) = {
        let point = ed.active_buffer().point;
        let buf = ed.active_buffer_mut();
        let line_idx = buf.text.pos_to_line(point);
        let (line_start, _) = buf.text.line_range(line_idx);
        let text = buf.text.line_text(line_idx);
        let offset = point.saturating_sub(line_start).min(text.chars().count());
        (text, offset)
    };
    let token = crate::ffap::token_at(&line_text, offset)
        .filter(|t| crate::ffap::parse_target(t).is_some());
    let Some(token) = token else {
        // Emacs ffap: no guess at point behaves like plain find-file.
        let initial = dir_with_slash(&ed.active_buffer_dir());
        ed.open_minibuffer(MinibufferMode::FindFile, "Find file: ", &initial);
        return;
    };
    // Emacs ffap puts the guess in the minibuffer so it can be edited; RET
    // accepts it and opens the target.
    ed.open_minibuffer(MinibufferMode::FindFileAtPoint, "Find file: ", &token);
}

fn open_ffap_token(ed: &mut Editor, token: &str) {
    let Some(target) = crate::ffap::parse_target(token) else {
        ed.message(format!("No target: {token}"));
        return;
    };
    match target {
        crate::ffap::Target::Url(url) => match crate::ffap::open_url(&url) {
            Ok(()) => ed.message(format!("Opening {url}")),
            Err(e) => ed.message(e),
        },
        crate::ffap::Target::Local { raw, line, col } => {
            let base = ed.active_buffer_dir();
            let path = crate::ffap::resolve_local(&raw, &base);
            if path.is_dir() {
                if let Err(e) = ed.open_directory(&path) {
                    ed.message(e);
                }
                return;
            }
            // Like find-file: a nonexistent path opens as a new-file buffer.
            if let Err(e) = ed.open_file(&path) {
                ed.message(e);
                return;
            }
            if let Some(line_no) = line {
                let buf = ed.active_buffer_mut();
                let max_line = buf.text.line_count().saturating_sub(1);
                let target_line = line_no.saturating_sub(1).min(max_line);
                let target_col = col.unwrap_or(1).saturating_sub(1);
                buf.point = buf.text.line_col_to_pos(target_line, target_col);
                ed.ensure_active_visible();
            }
        }
    }
}

fn dir_with_slash(dir: &Path) -> String {
    let s = dir.to_string_lossy();
    if s.is_empty() || s.ends_with('/') {
        s.into_owned()
    } else {
        format!("{s}/")
    }
}

/// Delete the active region when Delete Selection mode is on and the region is
/// non-empty. Returns `true` if text was deleted. Used by both command
/// dispatch and self-insert handling in `Editor::handle_key`.
pub(crate) fn delete_region_if_active(ed: &mut Editor) -> bool {
    if !ed.delete_selection_mode || ed.active_buffer().read_only {
        return false;
    }
    let Some((lo, hi)) = ed.active_buffer().active_region() else {
        return false;
    };
    if lo >= hi {
        return false;
    }
    ed.active_buffer_mut().delete(lo, hi);
    ed.active_buffer_mut().deactivate_mark();
    true
}

fn move_current_line(ed: &mut Editor, down: bool, count: usize) {
    if check_ro(ed) {
        return;
    }
    if count == 0 {
        return;
    }
    let buf = ed.active_buffer_mut();
    if buf.mark_active
        && let Some((lo, hi)) = buf.active_region()
    {
        move_region_lines(buf, lo, hi, down, count);
    } else {
        move_single_line(buf, down, count);
    }
}

fn move_single_line(buf: &mut Buffer, down: bool, count: usize) {
    let initial_line = buf.text.pos_to_line(buf.point);
    let (initial_start, _) = buf.text.line_range(initial_line);
    let col_off = buf.point.saturating_sub(initial_start);
    let mut line = initial_line;
    for _ in 0..count {
        let total = buf.text.line_count();
        let trailing_newline =
            buf.text.len_chars() > 0 && buf.text.char_at(buf.text.len_chars() - 1) == Some('\n');
        let last_movable = if trailing_newline {
            total.saturating_sub(2)
        } else {
            total.saturating_sub(1)
        };
        if line > last_movable {
            break;
        }
        if down {
            if line >= last_movable {
                break;
            }
            let (cs, ce) = buf.text.line_range(line);
            let (ns, ne) = buf.text.line_range(line + 1);
            let current = buf.text.slice(cs, ce);
            let next = buf.text.slice(ns, ne);
            let replacement = format!("{next}\n{current}");
            buf.delete(cs, ne);
            buf.insert(cs, &replacement, false);
            line += 1;
            let (new_start, _) = buf.text.line_range(line);
            buf.point = (new_start + col_off).min(buf.text.len_chars());
        } else {
            if line == 0 {
                break;
            }
            let (ps, pe) = buf.text.line_range(line - 1);
            let (cs, ce) = buf.text.line_range(line);
            let prev = buf.text.slice(ps, pe);
            let current = buf.text.slice(cs, ce);
            let replacement = format!("{current}\n{prev}");
            buf.delete(ps, ce);
            buf.insert(ps, &replacement, false);
            line -= 1;
            let (new_start, _) = buf.text.line_range(line);
            buf.point = (new_start + col_off).min(buf.text.len_chars());
        }
    }
}

fn line_col_clamped(buf: &mut Buffer, line: usize, col: usize) -> usize {
    let total = buf.text.line_count();
    let len = buf.text.len_chars();
    if line >= total {
        return len;
    }
    let (start, end) = buf.text.line_range(line);
    (start + col).min(end)
}

fn move_region_lines(buf: &mut Buffer, lo: usize, hi: usize, down: bool, count: usize) {
    let len = buf.text.len_chars();
    let lo = lo.min(len);
    let hi = hi.min(len);
    if hi <= lo {
        return;
    }

    let lo_line = buf.text.pos_to_line(lo);
    let mut hi_line = buf.text.pos_to_line(hi);
    let trailing_boundary = hi == buf.text.line_start(hi_line);
    if trailing_boundary && hi_line > lo_line {
        hi_line -= 1;
    }
    if hi_line < lo_line {
        hi_line = lo_line;
    }

    let total = buf.text.line_count();
    let trailing_newline = len > 0 && buf.text.char_at(len - 1) == Some('\n');
    let last_movable = if trailing_newline {
        total.saturating_sub(2)
    } else {
        total.saturating_sub(1)
    };
    if hi_line > last_movable {
        return;
    }

    let block_len = hi_line - lo_line + 1;
    let steps = if down {
        last_movable.saturating_sub(hi_line).min(count)
    } else {
        lo_line.min(count)
    };
    if steps == 0 {
        return;
    }

    let old_point = buf.point.min(len);
    let old_mark = buf.mark.map(|m| m.min(len));
    let point_line = buf.text.pos_to_line(old_point);
    let (point_start, _) = buf.text.line_range(point_line);
    let point_col = old_point.saturating_sub(point_start);
    let mark_info = old_mark.map(|m| {
        let line = buf.text.pos_to_line(m);
        let (start, _) = buf.text.line_range(line);
        (m, line, m.saturating_sub(start))
    });

    let map_position = |pos: usize, old_line: usize, col: usize| -> (usize, usize) {
        if trailing_boundary && pos == hi {
            let new_hi = if down {
                hi_line + steps
            } else {
                hi_line - steps
            };
            return (new_hi + 1, 0);
        }
        if old_line >= lo_line && old_line <= hi_line {
            let new_line = if down {
                old_line + steps
            } else {
                old_line - steps
            };
            (new_line, col)
        } else if down && old_line > hi_line && old_line <= hi_line + steps {
            (old_line - block_len, col)
        } else if !down && old_line < lo_line && old_line + steps >= lo_line {
            (old_line + block_len, col)
        } else {
            (old_line, col)
        }
    };

    let (new_point_line, new_point_col) = map_position(old_point, point_line, point_col);
    let new_mark_info = mark_info.map(|(pos, line, col)| {
        let (new_line, new_col) = map_position(pos, line, col);
        (new_line, new_col)
    });

    let (span_lo, span_hi) = if down {
        (lo_line, hi_line + steps)
    } else {
        (lo_line - steps, hi_line)
    };
    let span_count = span_hi - span_lo + 1;
    let mut old_starts = Vec::with_capacity(span_count);
    let mut old_lens = Vec::with_capacity(span_count);
    let mut contents = Vec::with_capacity(span_count);
    for line in span_lo..=span_hi {
        let (start, end) = buf.text.line_range(line);
        old_starts.push(start);
        old_lens.push(end - start);
        contents.push(buf.text.slice(start, end));
    }

    let mut new_order = Vec::with_capacity(span_count);
    if down {
        for line in (hi_line + 1)..=(hi_line + steps) {
            new_order.push(line - span_lo);
        }
        for line in lo_line..=hi_line {
            new_order.push(line - span_lo);
        }
    } else {
        for line in lo_line..=hi_line {
            new_order.push(line - span_lo);
        }
        for line in span_lo..=(lo_line - 1) {
            new_order.push(line - span_lo);
        }
    }

    let mut replacement = String::new();
    for (idx, &old_idx) in new_order.iter().enumerate() {
        if idx > 0 {
            replacement.push('\n');
        }
        replacement.push_str(&contents[old_idx]);
    }

    let span_start = old_starts[0];
    let span_end = old_starts[span_count - 1] + old_lens[span_count - 1];
    buf.delete(span_start, span_end);
    buf.insert(span_start, &replacement, false);

    let new_point = line_col_clamped(buf, new_point_line, new_point_col);
    buf.point = new_point;
    if let Some((new_line, new_col)) = new_mark_info {
        buf.mark = Some(line_col_clamped(buf, new_line, new_col));
    }
}

fn check_ro(ed: &mut Editor) -> bool {
    if ed.active_buffer().read_only {
        ed.message("Buffer is read-only");
        true
    } else {
        false
    }
}

fn move_vertical(ed: &mut Editor, delta: isize) {
    if delta == 0 {
        return;
    }
    let Some(view) = ed.active_view_metrics() else {
        return;
    };
    let win_id = ed.active_window;
    let goal = ed.windows.find(win_id).and_then(|w| w.goal_col);
    let buf_id = ed.active_buffer_id();
    let Some(buf) = ed.buffers.iter_mut().find(|b| b.id == buf_id) else {
        return;
    };
    let len = buf.text.len_chars();
    let point = buf.point.min(len);
    let line = buf.text.pos_to_line(point);
    let (ls, le) = buf.text.line_range(line);
    let text = buf.text.slice(ls, le);
    let (prow, pcol) = layout::point_visual_position(
        &text,
        point.saturating_sub(ls),
        view.content_width,
        view.tab_width,
        view.truncate,
    );
    let target_col = goal.unwrap_or(pcol as usize);
    let total_lines = buf.text.line_count();

    let mut cur_line = line;
    let (mut cur_ls, mut cur_text, mut cur_rows) = layout::layout_buffer_line(buf, cur_line, &view);
    let mut row_idx = prow.min(cur_rows.len().saturating_sub(1));
    let mut remaining = delta;

    while remaining > 0 {
        if row_idx + 1 < cur_rows.len() {
            row_idx += 1;
            remaining -= 1;
        } else if cur_line + 1 < total_lines {
            cur_line += 1;
            let (l, t, r) = layout::layout_buffer_line(buf, cur_line, &view);
            cur_ls = l;
            cur_text = t;
            cur_rows = r;
            row_idx = 0;
            remaining -= 1;
        } else {
            break;
        }
    }
    while remaining < 0 {
        if row_idx > 0 {
            row_idx -= 1;
            remaining += 1;
        } else if cur_line > 0 {
            cur_line -= 1;
            let (l, t, r) = layout::layout_buffer_line(buf, cur_line, &view);
            cur_ls = l;
            cur_text = t;
            cur_rows = r;
            row_idx = cur_rows.len().saturating_sub(1);
            remaining += 1;
        } else {
            break;
        }
    }

    let row = cur_rows
        .get(row_idx)
        .copied()
        .unwrap_or(RowSpan {
            start: 0,
            end: cur_text.chars().count(),
        });
    let pos_in_line = layout::pos_at_visual_col(&cur_text, &row, target_col, view.tab_width);
    buf.point = (cur_ls + pos_in_line).min(buf.text.len_chars());
    if let Some(w) = ed.windows.find_mut(win_id) {
        w.goal_col = Some(target_col);
    }
}

fn goto_line(ed: &mut Editor, line_1based: usize) {
    let buf = ed.active_buffer_mut();
    let total = buf.text.line_count();
    let target = line_1based.saturating_sub(1).min(total.saturating_sub(1));
    buf.point = buf.text.line_start(target);
}

fn find_sexp_end(buf: &Buffer, from: usize) -> usize {
    let len = buf.text.len_chars();
    let mut pos = from.min(len);
    while pos < len {
        match buf.text.char_at(pos) {
            Some(c) if c.is_whitespace() => pos = (pos + 1).min(buf.text.len_chars()),
            _ => break,
        }
    }
    if pos >= len {
        return len;
    }
    let Some(start_ch) = buf.text.char_at(pos) else {
        return len;
    };
    let closer = match start_ch {
        '(' => Some(')'),
        '[' => Some(']'),
        '{' => Some('}'),
        _ => None,
    };
    if let Some(close) = closer {
        let mut depth = 0i32;
        let mut p = pos;
        while p < len {
            let Some(c) = buf.text.char_at(p) else {
                break;
            };
            if c == '"' {
                // Skip over a double-quoted string literal.
                p = (p + 1).min(buf.text.len_chars());
                while p < len {
                    match buf.text.char_at(p) {
                        Some('\\') => {
                            p = (p + 1).min(buf.text.len_chars());
                            if p < len {
                                p = (p + 1).min(buf.text.len_chars());
                            }
                        }
                        Some('"') => {
                            p = (p + 1).min(buf.text.len_chars());
                            break;
                        }
                        Some(_) => p = (p + 1).min(buf.text.len_chars()),
                        None => break,
                    }
                }
                continue;
            }
            let next = (p + 1).min(buf.text.len_chars());
            if c == start_ch {
                depth += 1;
            } else if c == close {
                depth -= 1;
                if depth == 0 {
                    return next;
                }
            }
            p = next;
        }
        return len;
    }
    if start_ch == '"' {
        let mut p = (pos + 1).min(buf.text.len_chars());
        while p < len {
            match buf.text.char_at(p) {
                Some('\\') => {
                    p = (p + 1).min(buf.text.len_chars());
                    if p < len {
                        p = (p + 1).min(buf.text.len_chars());
                    }
                }
                Some('"') => return (p + 1).min(buf.text.len_chars()),
                Some(_) => p = (p + 1).min(buf.text.len_chars()),
                None => break,
            }
        }
        return len;
    }
    // Symbol / word atom: up to whitespace or delimiter.
    let mut p = pos;
    while p < len {
        match buf.text.char_at(p) {
            Some(c)
                if !c.is_whitespace()
                    && !matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | '"') =>
            {
                p = (p + 1).min(buf.text.len_chars());
            }
            _ => break,
        }
    }
    p
}

fn move_sexp(ed: &mut Editor, dir: i64) {
    if dir == 0 {
        return;
    }
    let count = dir.unsigned_abs() as usize;
    let buf = ed.active_buffer_mut();
    for _ in 0..count {
        buf.point = if dir > 0 {
            find_sexp_end(buf, buf.point)
        } else {
            find_sexp_start(buf, buf.point)
        };
    }
}

fn find_open_quote_backward(buf: &Buffer, close_pos: usize) -> Option<usize> {
    let mut p = close_pos;
    while p > 0 {
        let q = p.saturating_sub(1);
        if buf.text.char_at(q) == Some('"') {
            let mut backslashes = 0usize;
            let mut k = q;
            while k > 0 {
                let kp = k.saturating_sub(1);
                if buf.text.char_at(kp) == Some('\\') {
                    backslashes += 1;
                    k = kp;
                } else {
                    break;
                }
            }
            if backslashes % 2 == 0 {
                return Some(q);
            }
        }
        p = q;
    }
    None
}

fn find_sexp_start(buf: &Buffer, from: usize) -> usize {
    let len = buf.text.len_chars();
    let mut pos = from.min(len);
    while pos > 0 {
        let prev = pos.saturating_sub(1);
        match buf.text.char_at(prev) {
            Some(c) if c.is_whitespace() => pos = prev,
            _ => break,
        }
    }
    if pos == 0 {
        return 0;
    }
    let prev = pos.saturating_sub(1);
    let ch = match buf.text.char_at(prev) {
        Some(c) => c,
        None => return prev,
    };
    match ch {
        '(' | '[' | '{' => prev,
        ')' | ']' | '}' => {
            let (open, close) = match ch {
                ')' => ('(', ')'),
                ']' => ('[', ']'),
                _ => ('{', '}'),
            };
            let mut depth = 0i32;
            let mut p = pos;
            while p > 0 {
                let q = p.saturating_sub(1);
                let Some(c) = buf.text.char_at(q) else {
                    p = q;
                    continue;
                };
                if c == '"' {
                    if let Some(open_quote) = find_open_quote_backward(buf, q) {
                        p = open_quote;
                        continue;
                    }
                    p = q;
                    continue;
                }
                if c == close {
                    depth += 1;
                } else if c == open {
                    depth -= 1;
                    if depth == 0 {
                        return q;
                    }
                }
                p = q;
            }
            0
        }
        '"' => find_open_quote_backward(buf, prev).unwrap_or(prev),
        _ => {
            let mut p = pos;
            while p > 0 {
                let q = p.saturating_sub(1);
                match buf.text.char_at(q) {
                    Some(c)
                        if !c.is_whitespace()
                            && !matches!(c, '(' | ')' | '[' | ']' | '{' | '}' | '"') =>
                    {
                        p = q;
                    }
                    _ => break,
                }
            }
            p
        }
    }
}

fn mark_sexp(ed: &mut Editor, raw_count: i64) {
    let buf = ed.active_buffer_mut();
    let len = buf.text.len_chars();
    let existing_mark = buf.mark.filter(|_| buf.mark_active);
    if raw_count == 0 {
        if existing_mark.is_none() {
            buf.set_mark(buf.point);
        }
        return;
    }
    if raw_count < 0 {
        let n = raw_count.unsigned_abs() as usize;
        match existing_mark {
            Some(_mark) => {
                // Keep mark fixed and move point backward over sexps.
                let mut target = buf.point.min(len);
                for _ in 0..n {
                    target = find_sexp_start(buf, target);
                }
                buf.point = target;
                buf.mark_active = true;
            }
            None => {
                let origin = buf.point.min(len);
                let mut target = origin;
                for _ in 0..n {
                    target = find_sexp_start(buf, target);
                }
                buf.set_mark(target);
                buf.point = origin;
                buf.mark_active = true;
            }
        }
        ed.message("Mark set");
        return;
    }
    let n = raw_count as usize;
    match existing_mark {
        Some(mark) => {
            // Extend point in the region's direction while keeping mark fixed.
            if buf.point < mark {
                let mut target = buf.point.min(len);
                for _ in 0..n {
                    target = find_sexp_start(buf, target);
                }
                buf.point = target;
            } else {
                let mut end = buf.point.min(len);
                for _ in 0..n {
                    end = find_sexp_end(buf, end);
                }
                buf.point = end.min(len);
            }
            buf.mark_active = true;
        }
        None => {
            let origin = buf.point.min(len);
            let mut end = origin;
            for _ in 0..n {
                end = find_sexp_end(buf, end);
            }
            buf.set_mark(origin);
            buf.point = end.min(len);
            buf.mark_active = true;
        }
    }
    ed.message("Mark set");
}

fn encode_qr_extra(
    is_re: bool,
    region: Option<(usize, usize)>,
    pattern: Option<&str>,
) -> String {
    let prefix = if is_re { "R" } else { "L" };
    let mode_part = match region {
        Some((lo, hi)) => format!("{prefix}:{lo}:{hi}"),
        None => prefix.to_string(),
    };
    match pattern {
        Some(pat) => format!("{mode_part}\0{pat}"),
        None => mode_part,
    }
}

fn decode_qr_extra(extra: &str) -> (bool, Option<(usize, usize)>, Option<String>) {
    let (mode_part, pat) = match extra.split_once('\0') {
        Some((m, p)) => (m, Some(p.to_string())),
        None => (extra, None),
    };
    let mut parts = mode_part.splitn(3, ':');
    let kind = parts.next().unwrap_or("L");
    let is_re = kind == "R";
    let lo = parts.next().and_then(|s| s.parse::<usize>().ok());
    let hi = parts.next().and_then(|s| s.parse::<usize>().ok());
    let region = match (lo, hi) {
        (Some(lo), Some(hi)) => Some((lo, hi)),
        _ => None,
    };
    (is_re, region, pat)
}

fn indent_for_tab(ed: &mut Editor) -> bool {
    let mode = ed.active_buffer().major_mode;
    if !mode.auto_indents_on_ret() {
        return false;
    }
    let region = ed
        .active_buffer()
        .active_region()
        .filter(|&(lo, hi)| hi > lo);
    if let Some((lo, hi)) = region {
        let lines: Vec<usize> = {
            let buf = ed.active_buffer();
            let start_line = buf.text.pos_to_line(lo);
            let end_line = buf.text.pos_to_line(hi);
            (start_line..=end_line).collect()
        };
        let buf = ed.active_buffer_mut();
        let tab_width = buf.tab_width.max(1);
        let indent_tabs_mode = buf.indent_tabs_mode;
        for line_idx in lines.into_iter().rev() {
            let (ls, le) = buf.text.line_range(line_idx);
            let text = buf.text.slice(ls, le);
            let desired = crate::indent::indentation_for_line(
                mode,
                &buf.text,
                line_idx,
                tab_width,
                indent_tabs_mode,
            );
            let cur_ws = crate::indent::leading_ws(&text);
            if cur_ws != desired {
                let ws_len = cur_ws.chars().count();
                buf.delete(ls, ls + ws_len);
                buf.insert(ls, &desired, false);
            }
        }
        buf.deactivate_mark();
        return true;
    }
    let buf = ed.active_buffer_mut();
    let line_idx = buf.text.pos_to_line(buf.point);
    let (ls, le) = buf.text.line_range(line_idx);
    let (_, col) = buf.text.pos_to_line_col(buf.point);
    let tab_width = buf.tab_width.max(1);
    let indent_tabs_mode = buf.indent_tabs_mode;
    let cur_line = buf.text.slice(ls, le);
    let cur_ws = crate::indent::leading_ws(&cur_line);
    let ws_len = cur_ws.chars().count();
    // When point is past the leading indentation (e.g. after code), fall back
    // to regular tab-stop insertion rather than rewriting the line's indent.
    if col > ws_len {
        return false;
    }
    let mut desired = crate::indent::indentation_for_line(
        mode,
        &buf.text,
        line_idx,
        tab_width,
        indent_tabs_mode,
    );
    if desired == cur_ws {
        // Cycle one indentation level on repeated TAB within leading ws.
        if indent_tabs_mode {
            desired.push('\t');
        } else {
            desired.push_str(&" ".repeat(tab_width));
        }
    }
    let old_ws_len = ws_len;
    let new_ws_len = desired.chars().count();
    buf.delete(ls, ls + ws_len);
    buf.insert(ls, &desired, false);
    buf.point = if col <= old_ws_len {
        ls + new_ws_len
    } else {
        let p = buf.point;
        p.saturating_add(new_ws_len).saturating_sub(old_ws_len)
    };
    buf.deactivate_mark();
    true
}

enum WordCase {
    Upper,
    Lower,
    Capitalize,
}

fn transform_word(ed: &mut Editor, mode: WordCase) {
    if check_ro(ed) {
        return;
    }
    let buf = ed.active_buffer_mut();
    let start = buf.point;
    let end = crate::buffer::word_end(&buf.text, start);
    if start >= end {
        return;
    }
    let raw = buf.text.slice(start, end);
    let transformed = match mode {
        WordCase::Upper => raw.to_uppercase(),
        WordCase::Lower => raw.to_lowercase(),
        WordCase::Capitalize => {
            let mut out = String::with_capacity(raw.len());
            let mut seen_alnum = false;
            for c in raw.chars() {
                if !seen_alnum && c.is_alphanumeric() {
                    out.extend(c.to_uppercase());
                    seen_alnum = true;
                } else {
                    out.extend(c.to_lowercase());
                }
            }
            out
        }
    };
    buf.delete(start, end);
    buf.insert(start, &transformed, false);
    buf.point = (start + transformed.chars().count()).min(buf.text.len_chars());
}

fn horiz_ws_bounds(buf: &Buffer) -> (usize, usize) {
    let mut s = buf.point;
    let mut e = buf.point;
    while s > 0 {
        let prev = s.saturating_sub(1);
        if matches!(buf.text.char_at(prev), Some(' ' | '\t')) {
            s = prev;
        } else {
            break;
        }
    }
    while e < buf.text.len_chars() {
        if matches!(buf.text.char_at(e), Some(' ' | '\t')) {
            e = (e + 1).min(buf.text.len_chars());
        } else {
            break;
        }
    }
    (s, e)
}

fn comment_dwim(ed: &mut Editor) {
    if check_ro(ed) {
        return;
    }
    let Some(prefix) = ed.active_buffer().comment_prefix().map(str::to_string) else {
        let mut mb = minibuffer::Minibuffer::new(
            MinibufferMode::CommentPrefix,
            "Comment prefix: ",
            "",
        );
        mb.extra = Some("comment-dwim".to_string());
        ed.minibuffer = Some(mb);
        refresh_minibuffer_completions(ed);
        return;
    };
    let prefix = prefix.as_str();
    let buf = ed.active_buffer_mut();
    let (start_line, end_line) = if let Some((lo, hi)) = buf.active_region() {
        let sl = buf.text.pos_to_line(lo);
        let mut el = buf.text.pos_to_line(hi);
        if hi > lo && buf.text.line_start(el) == hi {
            el = el.saturating_sub(1);
        }
        (sl, el)
    } else {
        let l = buf.text.pos_to_line(buf.point);
        (l, l)
    };
    if end_line < start_line {
        return;
    }

    let lines: Vec<String> = (start_line..=end_line)
        .map(|l| buf.text.line_text(l))
        .collect();
    let all_commented = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .all(|l| l.trim_start().starts_with(prefix));

    for line in (start_line..=end_line).rev() {
        let (ls, le) = buf.text.line_range(line);
        let text = buf.text.slice(ls, le);
        if text.trim().is_empty() {
            continue;
        }
        let mut indent = 0usize;
        for ch in text.chars() {
            if ch == ' ' || ch == '\t' {
                indent += 1;
            } else {
                break;
            }
        }
        if all_commented {
            let rest: String = text.chars().skip(indent).collect();
            if let Some(rest) = rest.strip_prefix(prefix) {
                let remove =
                    prefix.chars().count() + if rest.starts_with(' ') { 1 } else { 0 };
                buf.delete(ls + indent, ls + indent + remove);
            }
        } else {
            buf.insert(ls + indent, &format!("{prefix} "), false);
        }
    }
}

fn fill_paragraph(ed: &mut Editor) {
    let buf = ed.active_buffer_mut();
    let fill_col = buf.fill_column.max(20);
    let total = buf.text.line_count();
    let cur_line = buf.text.pos_to_line(buf.point);
    if buf.text.line_text(cur_line).trim().is_empty() {
        return;
    }
    let mut p_start = cur_line;
    while p_start > 0 && !buf.text.line_text(p_start - 1).trim().is_empty() {
        p_start -= 1;
    }
    let mut p_end = cur_line;
    while p_end + 1 < total && !buf.text.line_text(p_end + 1).trim().is_empty() {
        p_end += 1;
    }
    let (s_byte, _) = buf.text.line_range(p_start);
    let (_, e_byte) = buf.text.line_range(p_end);
    let raw = buf.text.slice(s_byte, e_byte);
    let words: Vec<&str> = raw.split_whitespace().collect();
    if words.is_empty() {
        return;
    }
    let mut lines = Vec::new();
    let mut line = String::new();
    for w in words {
        if line.is_empty() {
            line.push_str(w);
        } else if line.chars().count() + 1 + w.chars().count() <= fill_col {
            line.push(' ');
            line.push_str(w);
        } else {
            lines.push(line);
            line = w.to_string();
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    let refilled = lines.join("\n");
    buf.delete(s_byte, e_byte);
    buf.insert(s_byte, &refilled, false);
    buf.point = (s_byte + refilled.chars().count()).min(buf.text.len_chars());
}

fn start_isearch(ed: &mut Editor, dir: SearchDir, is_regex: bool) {
    let pt = ed.active_buffer().point;
    let top = ed.active_window_top();
    ed.isearch = Some(ISearchState::new(dir, is_regex, pt, top));
    ed.echo_msg = None;
}

pub fn handle_isearch_key(ed: &mut Editor, key: KeyStroke) {
    match key {
        k if k == KeyStroke::ctrl('s') => {
            if let Some(is) = ed.isearch.as_mut() {
                if is.query.is_empty() && !ed.last_search_query.is_empty() {
                    is.query = ed.last_search_query.clone();
                }
                is.dir = SearchDir::Forward;
            }
            recompute_isearch(ed, true);
        }
        k if k == KeyStroke::ctrl('r') => {
            if let Some(is) = ed.isearch.as_mut() {
                if is.query.is_empty() && !ed.last_search_query.is_empty() {
                    is.query = ed.last_search_query.clone();
                }
                is.dir = SearchDir::Backward;
            }
            recompute_isearch(ed, true);
        }
        k if k == KeyStroke::ctrl('w') => {
            let word = {
                let buf = ed.active_buffer();
                let start = buf.point;
                let end = crate::buffer::word_end(&buf.text, start);
                buf.text.slice(start, end)
            };
            if let Some(is) = ed.isearch.as_mut() {
                is.query.push_str(&word);
            }
            recompute_isearch(ed, false);
        }
        k if k.code == Key::Backspace => {
            if let Some(is) = ed.isearch.as_mut() {
                is.query.pop();
            }
            recompute_isearch(ed, false);
        }
        k if k.code == Key::Enter => {
            if let Some(is) = ed.isearch.take() {
                if !is.query.is_empty() {
                    ed.last_search_query = is.query;
                }
                ed.active_buffer_mut().set_mark(is.origin_point);
                ed.active_buffer_mut().deactivate_mark();
            }
        }
        k if !k.ctrl && !k.meta => {
            if let Key::Char(c) = k.code {
                if let Some(is) = ed.isearch.as_mut() {
                    is.query.push(c);
                }
                recompute_isearch(ed, false);
            } else {
                ed.isearch = None;
                ed.handle_key(k);
            }
        }
        other => {
            if let Some(is) = ed.isearch.take()
                && !is.query.is_empty()
            {
                ed.last_search_query = is.query;
            }
            ed.handle_key(other);
        }
    }
}

fn recompute_isearch(ed: &mut Editor, advance: bool) {
    let buf_id = ed.active_buffer_id();
    let new_pt = {
        let Editor { buffers, isearch, .. } = ed;
        let Some(buf) = buffers.iter_mut().find(|b| b.id == buf_id) else {
            return;
        };
        let cur_pt = buf.point;
        let len = buf.text.len_chars();
        let use_rope = isearch
            .as_ref()
            .is_some_and(|is| is.can_use_rope_search());
        if use_rope {
            isearch
                .as_mut()
                .and_then(|is| is.recompute_literal(&buf.text, cur_pt, advance))
                .map(|pt| pt.min(len))
        } else {
            let text = buf.search_text_snapshot();
            isearch
                .as_mut()
                .and_then(|is| is.recompute_incremental(text, cur_pt, advance))
                .map(|pt| pt.min(len))
        }
    };
    if let Some(pt) = new_pt {
        ed.active_buffer_mut().point = pt;
        ed.ensure_active_visible();
    }
}

pub fn handle_query_replace_key(ed: &mut Editor, key: KeyStroke) {
    if ed.query_replace.is_none() {
        return;
    }
    if ed.active_buffer().read_only {
        ed.query_replace = None;
        ed.message("Buffer is read-only");
        return;
    }
    let Some((s, e)) = ed.query_replace.as_ref().and_then(|q| q.current) else {
        ed.query_replace = None;
        return;
    };
    if (key.ctrl || key.meta) && key.code != Key::Esc {
        return;
    }
    match key.code {
        Key::Char('y') | Key::Char(' ') => {
            let inserted = apply_qr_once(ed, s, e);
            advance_qr(ed, s + inserted);
        }
        Key::Char('.') => {
            apply_qr_once(ed, s, e);
            let count = ed.query_replace.take().map(|q| q.replaced_count).unwrap_or(1);
            ed.message(format!("Replaced {count} occurrence(s)"));
        }
        Key::Char('!') => {
            let total = ed
                .query_replace
                .as_ref()
                .map(|q| q.replaced_count)
                .unwrap_or(0);
            let region_hi = ed
                .query_replace
                .as_ref()
                .and_then(|q| q.region.map(|(_, hi)| hi));
            let buf_id = ed.active_buffer_id();
            let old_len = ed.active_buffer().text.len_chars();
            let replacement = {
                let Editor {
                    buffers,
                    query_replace,
                    ..
                } = ed;
                let Some(buf) = buffers.iter_mut().find(|b| b.id == buf_id) else {
                    return;
                };
                let text = buf.search_text_snapshot();
                query_replace
                    .as_ref()
                    .and_then(|q| q.replace_all_from(text, s))
            };
            let total = if let Some((new_suffix, count)) = replacement
                && count > 0
            {
                let start = s.min(old_len);
                let end = region_hi
                    .map(|hi| hi.min(old_len))
                    .unwrap_or(old_len);
                let buf = ed.active_buffer_mut();
                buf.undo.break_undo_chain();
                buf.undo.push_boundary();
                buf.delete(start, end);
                buf.insert(start, &new_suffix, false);
                buf.point = start + new_suffix.chars().count();
                total + count
            } else {
                total
            };
            ed.query_replace = None;
            ed.ensure_active_visible();
            ed.message(format!("Replaced {total} occurrence(s)"));
        }
        Key::Char('n') | Key::Backspace => {
            let next = if e > s {
                e
            } else {
                (s + 1).min(ed.active_buffer().text.len_chars())
            };
            advance_qr(ed, next);
        }
        Key::Char('q') | Key::Enter | Key::Esc => {
            let count = ed.query_replace.take().map(|q| q.replaced_count).unwrap_or(0);
            ed.message(format!("Replaced {count} occurrence(s)"));
        }
        _ => {}
    }
}

fn apply_qr_once(ed: &mut Editor, s: usize, e: usize) -> usize {
    let buf_id = ed.active_buffer_id();
    let Editor {
        buffers,
        query_replace,
        ..
    } = ed;
    let Some(qr) = query_replace.as_ref() else {
        return 0;
    };
    let Some(idx) = buffers.iter().position(|b| b.id == buf_id) else {
        return 0;
    };
    if buffers[idx].read_only {
        return 0;
    }
    let matched = buffers[idx].text.slice(s, e);
    let repl = qr.expand_replacement(&matched);
    let len = repl.chars().count();
    let delta = len as isize - (e.saturating_sub(s)) as isize;
    let buf = &mut buffers[idx];
    buf.delete(s, e);
    buf.insert(s, &repl, false);
    buf.point = s + len;
    if let Some(q) = query_replace.as_mut() {
        q.replaced_count += 1;
        if let Some((lo, hi)) = q.region.as_mut() {
            *hi = (*hi as isize + delta).max(*lo as isize) as usize;
        }
    }
    len
}

fn advance_qr(ed: &mut Editor, from: usize) {
    let buf_id = ed.active_buffer_id();
    let found = {
        let Editor { buffers, query_replace, .. } = ed;
        let Some(buf) = buffers.iter_mut().find(|b| b.id == buf_id) else {
            return;
        };
        let Some(qr) = query_replace.as_mut() else {
            return;
        };
        match qr.find_next_on_buffer(&buf.text, from) {
            BufferMatch::Literal(found) => found,
            BufferMatch::Snapshot => {
                let text = buf.search_text_snapshot();
                qr.find_next(text, from)
            }
        }
    };
    if let Some((_, e)) = found {
        ed.active_buffer_mut().point = e;
        ed.ensure_active_visible();
    } else {
        let count = ed.query_replace.take().map(|q| q.replaced_count).unwrap_or(0);
        ed.message(format!("Replaced {count} occurrence(s)"));
    }
}

pub fn refresh_minibuffer_completions(ed: &mut Editor) {
    let Some(mini) = ed.minibuffer.as_ref() else {
        return;
    };
    let mode = mini.mode;
    let val = mini.value();
    let base_dir = mini.base_dir.clone();

    let candidates = match mode {
        m if m.is_path_mode() => minibuffer::complete_path_fido(
            &val,
            &base_dir,
            m.includes_current_dir_candidate(),
            true,
        ),
        MinibufferMode::SwitchBuffer => {
            let active_id = ed.active_buffer_id();
            let mut ids: Vec<BufferId> = Vec::new();
            for id in ed
                .recent_buffers
                .iter()
                .copied()
                .chain(ed.buffers.iter().map(|b| b.id))
            {
                if id != active_id
                    && !ids.contains(&id)
                    && ed.buffers.iter().any(|b| b.id == id)
                {
                    ids.push(id);
                }
            }
            ids.push(active_id);
            let items: Vec<minibuffer::CompletionCandidate> = ids
                .into_iter()
                .filter_map(|id| ed.buffers.iter().find(|b| b.id == id))
                .map(|b| minibuffer::CompletionCandidate::same(b.name.clone()))
                .collect();
            minibuffer::flex_filter(&val, items)
        }
        MinibufferMode::KillBuffer => {
            // Prefer the current buffer first so C-x k + RET acts like the
            // default prompt value.
            let active_name = ed.active_buffer().name.clone();
            let mut names: Vec<String> = Vec::with_capacity(ed.buffers.len());
            if ed.buffers.iter().any(|b| b.name == active_name) {
                names.push(active_name.clone());
            }
            for b in &ed.buffers {
                if b.name != active_name {
                    names.push(b.name.clone());
                }
            }
            let items: Vec<minibuffer::CompletionCandidate> = names
                .into_iter()
                .map(minibuffer::CompletionCandidate::same)
                .collect();
            minibuffer::flex_filter(&val, items)
        }
        MinibufferMode::ExecuteExtended => {
            let mut items: Vec<minibuffer::CompletionCandidate> = Vec::new();
            // Most recently used M-x commands first, then the full command
            // list (deduplicated) so history behaves like Emacs M-x + fido.
            for h in ed.history.get(MinibufferMode::ExecuteExtended).iter().rev() {
                if !items.iter().any(|c: &minibuffer::CompletionCandidate| c.value == *h) {
                    items.push(minibuffer::CompletionCandidate::same(h.clone()));
                }
            }
            for c in ALL_COMMANDS {
                if !items.iter().any(|it| it.value == c.name) {
                    items.push(minibuffer::CompletionCandidate::same(c.name));
                }
            }
            minibuffer::flex_filter(&val, items)
        }
        MinibufferMode::DescribeCommand => {
            let items: Vec<minibuffer::CompletionCandidate> = ALL_COMMANDS
                .iter()
                .map(|c| minibuffer::CompletionCandidate::same(c.name))
                .collect();
            minibuffer::flex_filter(&val, items)
        }
        MinibufferMode::InsertSnippet => {
            let mode = ed.active_buffer().major_mode;
            let items: Vec<minibuffer::CompletionCandidate> = ed
                .snippets
                .available(mode)
                .into_iter()
                .map(|s| minibuffer::CompletionCandidate::same(s.trigger))
                .collect();
            minibuffer::flex_filter(&val, items)
        }
        MinibufferMode::FdFind | MinibufferMode::SelectTag => {
            let items = ed
                .minibuffer
                .as_ref()
                .map(|m| m.source_candidates.clone())
                .unwrap_or_default();
            minibuffer::flex_filter(&val, items)
        }
        MinibufferMode::SelectTheme => {
            let items: Vec<minibuffer::CompletionCandidate> =
                crate::theme::theme_names()
                    .into_iter()
                    .map(minibuffer::CompletionCandidate::same)
                    .collect();
            minibuffer::flex_filter(&val, items)
        }
        MinibufferMode::YankHistory => {
            let items: Vec<minibuffer::CompletionCandidate> = ed
                .kill_ring
                .all_entries()
                .into_iter()
                .map(|entry| {
                    let display = if entry.contains('\n') {
                        format!("{}…", entry.lines().next().unwrap_or(""))
                    } else {
                        entry.clone()
                    };
                    minibuffer::CompletionCandidate {
                        display,
                        value: entry,
                    }
                })
                .collect();
            minibuffer::flex_filter(&val, items)
        }
        MinibufferMode::YesNoQuit
        | MinibufferMode::YesNoKillBuffer
        | MinibufferMode::DiredDeleteConfirm
        | MinibufferMode::ShellCommand
        | MinibufferMode::AsyncShellCommand
        | MinibufferMode::FindTag => Vec::new(),
        MinibufferMode::GotoLine
        | MinibufferMode::DiredChmod
        | MinibufferMode::CommentPrefix => {
            let items: Vec<minibuffer::CompletionCandidate> = ed
                .history
                .get(mode)
                .iter()
                .rev()
                .map(|h| minibuffer::CompletionCandidate::same(h.clone()))
                .collect();
            minibuffer::flex_filter(&val, items)
        }
        // Query-replace prompts show no fido candidates; history is scrolled
        // with M-n / M-p only.
        MinibufferMode::QueryReplaceSearch | MinibufferMode::QueryReplaceWith => Vec::new(),
        _ => Vec::new(),
    };

    if let Some(m) = ed.minibuffer.as_mut() {
        m.set_candidates(candidates);
    }
}

pub fn handle_minibuffer_key(ed: &mut Editor, key: KeyStroke) {
    let mut dirty = false;
    match key {
        k if k.code == Key::Enter => {
            if let Some(m) = ed.minibuffer.as_mut()
                && m.mode.drills_dir_on_ret()
                && let Some(cand) = m.selected()
                && cand.value.ends_with('/')
                && m.value() != cand.value
            {
                let next = cand.value.clone();
                m.set_value(&next);
                refresh_minibuffer_completions(ed);
                return;
            }
            let Some(mini) = ed.minibuffer.take() else {
                return;
            };
            let literal = mini.value();
            let val = if mini.mode.accepts_match_on_ret() {
                if mini.mode == MinibufferMode::KillBuffer && literal.is_empty() {
                    literal
                } else {
                    mini.selected()
                        .map(|c| c.value.clone())
                        .unwrap_or(literal)
                }
            } else {
                literal
            };
            ed.history.push(mini.mode, val.clone());
            ed.save_history();
            submit_minibuffer(ed, mini.mode, &val, mini.extra);
            return;
        }
        // `C-j` (`icomplete-fido-exit`): always submit exact literal input.
        k if k == KeyStroke::ctrl('j') => {
            let Some(mini) = ed.minibuffer.take() else {
                return;
            };
            let val = mini.value();
            ed.history.push(mini.mode, val.clone());
            ed.save_history();
            submit_minibuffer(ed, mini.mode, &val, mini.extra);
            return;
        }
        k if k == KeyStroke::ctrl('s') => {
            if let Some(m) = ed.minibuffer.as_mut() {
                m.rotate_next();
            }
            return;
        }
        k if k == KeyStroke::ctrl('r') => {
            if let Some(m) = ed.minibuffer.as_mut() {
                m.rotate_prev();
            }
            return;
        }
        k if k.code == Key::Tab => {
            complete_minibuffer(ed);
            return;
        }
        k if k.code == Key::Backspace && !k.meta && !k.ctrl => {
            if let Some(m) = ed.minibuffer.as_mut() {
                if m.should_backspace_updir() && m.backward_updir() {
                    dirty = true;
                } else {
                    m.delete_backward();
                    dirty = true;
                }
            }
        }
        k if k.code == Key::Delete || k == KeyStroke::ctrl('d') => {
            if let Some(m) = ed.minibuffer.as_mut() {
                m.delete_forward();
                dirty = true;
            }
        }
        k if k == KeyStroke::ctrl('a') || k.code == Key::Home => {
            if let Some(m) = ed.minibuffer.as_mut() {
                m.beginning_of_line();
            }
        }
        k if k == KeyStroke::ctrl('e') || k.code == Key::End => {
            if let Some(m) = ed.minibuffer.as_mut() {
                m.end_of_line();
            }
        }
        k if k == KeyStroke::ctrl('b')
            || (k.code == Key::Left && !k.ctrl && !k.meta) =>
        {
            if let Some(m) = ed.minibuffer.as_mut() {
                if m.point == 0 {
                    m.rotate_prev();
                } else {
                    m.backward_char();
                }
            }
        }
        k if k == KeyStroke::ctrl('f')
            || (k.code == Key::Right && !k.ctrl && !k.meta) =>
        {
            if let Some(m) = ed.minibuffer.as_mut() {
                if m.point == m.input.len_chars() {
                    m.rotate_next();
                } else {
                    m.forward_char();
                }
            }
        }
        k if k == KeyStroke::meta('b')
            || (k.code == Key::Left && k.ctrl && !k.meta) =>
        {
            if let Some(m) = ed.minibuffer.as_mut() {
                m.backward_word();
            }
        }
        k if k == KeyStroke::meta('f')
            || (k.code == Key::Right && k.ctrl && !k.meta) =>
        {
            if let Some(m) = ed.minibuffer.as_mut() {
                m.forward_word();
            }
        }
        k if k == KeyStroke::meta('<') => {
            if let Some(m) = ed.minibuffer.as_mut() {
                m.beginning_of_line();
            }
        }
        k if k == KeyStroke::meta('>') => {
            if let Some(m) = ed.minibuffer.as_mut() {
                m.end_of_line();
            }
        }
        k if k == KeyStroke::ctrl('k') => {
            let killed = ed
                .minibuffer
                .as_mut()
                .map(|m| m.kill_to_end())
                .unwrap_or_default();
            if !killed.is_empty() {
                ed.kill_ring.push(killed, false, false);
                dirty = true;
            }
        }
        k if k == KeyStroke::meta('d') => {
            let killed = ed
                .minibuffer
                .as_mut()
                .map(|m| m.kill_word())
                .unwrap_or_default();
            if !killed.is_empty() {
                ed.kill_ring.push(killed, false, false);
                dirty = true;
            }
        }
        k if k.code == Key::Backspace && (k.meta || k.ctrl) => {
            let mut updir = false;
            if let Some(m) = ed.minibuffer.as_mut()
                && m.mode.is_path_mode()
                && m.backward_updir()
            {
                updir = true;
                dirty = true;
            }
            if !updir {
                let killed = ed
                    .minibuffer
                    .as_mut()
                    .map(|m| m.backward_kill_word())
                    .unwrap_or_default();
                if !killed.is_empty() {
                    ed.kill_ring.push(killed, false, false);
                    dirty = true;
                }
            }
        }
        k if k == KeyStroke::ctrl('y') => {
            if let Some(clip) = ed.clipboard.paste()
                && !clip.is_empty()
                && ed.clipboard_last.as_deref() != Some(clip.as_str())
            {
                ed.clipboard_last = Some(clip.clone());
                ed.kill_ring.push(clip, false, false);
            }
            if let Some(y) = ed.kill_ring.yank().map(str::to_string)
                && let Some(m) = ed.minibuffer.as_mut()
            {
                m.insert_str(&y.replace('\n', " "));
                dirty = true;
            }
        }
        k if k == KeyStroke::ctrl('/') || k == KeyStroke::ctrl('_') => {
            if let Some(m) = ed.minibuffer.as_mut()
                && m.undo()
            {
                dirty = true;
            }
        }
        k if k == KeyStroke::ctrl('?') => {
            if let Some(m) = ed.minibuffer.as_mut()
                && m.redo()
            {
                dirty = true;
            }
        }
        k if k == KeyStroke::ctrl(' ') || k == KeyStroke::ctrl('@') => {
            if let Some(m) = ed.minibuffer.as_mut() {
                let pt = m.point;
                m.set_mark(pt);
            }
        }
        k if k == KeyStroke::ctrl('w') => {
            let killed = ed
                .minibuffer
                .as_mut()
                .and_then(|m| m.kill_region())
                .unwrap_or_default();
            if !killed.is_empty() {
                ed.kill_ring.push(killed, false, false);
                dirty = true;
            }
        }
        k if k == KeyStroke::meta('w') => {
            let copied = ed.minibuffer.as_mut().and_then(|m| m.copy_region());
            if let Some(text) = copied
                && !text.is_empty()
            {
                ed.kill_ring.push(text, false, false);
            }
        }
        k if k == KeyStroke::ctrl('x') => {
            // Reserved; no-op in minibuffer.
        }
        k if k == KeyStroke::meta('p') || k.code == Key::Up => {
            if let Some(m) = ed.minibuffer.as_mut() {
                m.history_prev(&ed.history);
                dirty = true;
            }
        }
        k if k == KeyStroke::meta('n') || k.code == Key::Down => {
            if let Some(m) = ed.minibuffer.as_mut() {
                m.history_next(&ed.history);
                dirty = true;
            }
        }
        k if !k.ctrl && !k.meta => {
            if let Key::Char(c) = k.code
                && let Some(m) = ed.minibuffer.as_mut()
            {
                m.insert_str(&c.to_string());
                dirty = true;
            }
        }
        _ => {}
    }

    if dirty {
        refresh_minibuffer_completions(ed);
    }
}

fn complete_minibuffer(ed: &mut Editor) {
    if let Some(m) = ed.minibuffer.as_mut()
        && m.mode.supports_inline_file_completion()
    {
        let full = m.value();
        let point = m.point.min(full.chars().count());
        let before: String = full.chars().take(point).collect();
        let token_start = before
            .char_indices()
            .rfind(|&(_, ch)| ch.is_whitespace() || matches!(ch, '"' | '\'' | '=' | ':'))
            .map(|(idx, ch)| before[..idx + ch.len_utf8()].chars().count())
            .unwrap_or(0);
        let token: String = before.chars().skip(token_start).collect();
        let cands = minibuffer::complete_path_fido(&token, &m.base_dir, false, true);
        if cands.is_empty() {
            return;
        }
        let replacement = if cands.len() == 1 {
            cands[0].value.clone()
        } else {
            // Longest common prefix among candidate values.
            let mut prefix = cands[0].value.clone();
            for c in &cands[1..] {
                let common_len = prefix
                    .chars()
                    .zip(c.value.chars())
                    .take_while(|(a, b)| a == b)
                    .map(|(a, _)| a.len_utf8())
                    .sum();
                prefix.truncate(common_len);
            }
            if prefix.len() > token.len() {
                prefix
            } else {
                cands[0].value.clone()
            }
        };
        m.replace_range(token_start, point, &replacement);
        return;
    }
    let selected_val = ed
        .minibuffer
        .as_ref()
        .and_then(|m| m.selected())
        .map(|c| c.value.clone());
    if let Some(val) = selected_val
        && let Some(m) = ed.minibuffer.as_mut()
    {
        m.set_value(&val);
        refresh_minibuffer_completions(ed);
    }
}

fn submit_minibuffer(ed: &mut Editor, mode: MinibufferMode, val: &str, extra: Option<String>) {
    match mode {
        MinibufferMode::FindFile => {
            if val.is_empty() {
                return;
            }
            let path = minibuffer::resolve_against(&ed.active_buffer_dir(), val);
            if let Err(e) = ed.open_file(&path) {
                ed.message(e);
            }
        }
        MinibufferMode::FindFileAtPoint => {
            if val.trim().is_empty() {
                return;
            }
            open_ffap_token(ed, val.trim());
        }
        MinibufferMode::WriteFile => {
            if val.is_empty() {
                return;
            }
            let path = minibuffer::resolve_against(&ed.active_buffer_dir(), val);
            if ed.whitespace_mode {
                ed.active_buffer_mut().delete_trailing_whitespace();
            }
            match ed.active_buffer_mut().save_to(&path) {
                Ok(bytes) => {
                    let cur_id = ed.active_buffer_id();
                    if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                        let current_name = ed.active_buffer().name.clone();
                        if current_name != name {
                            let new_name = ed.unique_buffer_name_excluding(name, Some(cur_id));
                            ed.active_buffer_mut().name = new_name;
                        }
                    }
                    ed.message(format!("Wrote {} ({bytes} bytes)", path.display()));
                }
                Err(e) => ed.message(format!("Write failed: {e}")),
            }
        }
        MinibufferMode::InsertFile => {
            if ed.active_buffer().read_only {
                ed.message("Buffer is read-only");
                return;
            }
            let path = minibuffer::resolve_against(&ed.active_buffer_dir(), val);
            match std::fs::read_to_string(&path) {
                Ok(content) => {
                    ed.active_buffer_mut().undo.break_undo_chain();
                    ed.active_buffer_mut().undo.push_boundary();
                    ed.active_buffer_mut().insert_at_point(&content, false);
                    ed.active_buffer_mut().deactivate_mark();
                    ed.ensure_active_visible();
                }
                Err(e) => ed.message(format!("Cannot read {}: {e}", path.display())),
            }
        }
        MinibufferMode::SwitchBuffer => {
            if val.is_empty() {
                return;
            }
            if let Some(existing) = ed.buffers.iter().find(|b| b.name == val) {
                let id = existing.id;
                ed.switch_active_window_to_buffer(id);
            } else {
                let id = ed.alloc_buffer_id();
                let mut buf = Buffer::new(id, val);
                buf.set_major_mode(crate::modes::detect_mode(Some(Path::new(&val)), ""));
                ed.buffers.push(buf);
                ed.switch_active_window_to_buffer(id);
            }
        }
        MinibufferMode::KillBuffer => {
            let target_name = if val.is_empty() {
                ed.active_buffer().name.clone()
            } else {
                val.to_string()
            };
            kill_buffer_by_name(ed, &target_name);
        }
        MinibufferMode::ExecuteExtended => {
            let trimmed = val.trim();
            if let Some(spec) = keymap::command_by_name(trimmed) {
                ed.execute_command(spec.id, None);
            } else {
                ed.message(format!("[No match: {trimmed}]"));
            }
        }
        MinibufferMode::GotoLine => {
            if let Ok(n) = val.trim().parse::<usize>() {
                goto_line(ed, n.max(1));
                ed.ensure_active_visible();
            } else {
                ed.message("Invalid line number");
            }
        }
        MinibufferMode::DescribeCommand => {
            if let Some(spec) = keymap::command_by_name(val.trim()) {
                let text = format!("{}\n\n{}\n", spec.name, spec.doc);
                ed.show_special_buffer("*Help*", ModeId::Help, &text);
            } else {
                ed.message(format!("Unknown command: {val}"));
            }
        }
        MinibufferMode::SelectTheme => {
            let name = val.trim();
            if let Some(theme) = crate::theme::theme_by_name(name) {
                ed.theme = theme;
                ed.theme_name = name.to_string();
                ed.message(format!("Loaded theme {name}"));
            } else {
                ed.message(format!("Unknown theme: {name}"));
            }
        }
        MinibufferMode::YesNoQuit => {
            if matches!(val.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                ed.quit = true;
            } else {
                ed.message("Cancelled");
            }
        }
        MinibufferMode::YesNoKillBuffer => {
            if matches!(val.trim().to_ascii_lowercase().as_str(), "y" | "yes")
                && let Some(name) = extra
            {
                force_kill_buffer(ed, &name);
            } else {
                ed.message("Cancelled");
            }
        }
        MinibufferMode::QueryReplaceSearch => {
            if val.is_empty() {
                return;
            }
            let (is_re, region, _) = extra
                .as_deref()
                .map(decode_qr_extra)
                .unwrap_or((false, None, None));
            let mut mb = crate::minibuffer::Minibuffer::new(
                MinibufferMode::QueryReplaceWith,
                format!("Query replace {val} with: "),
                "",
            );
            mb.extra = Some(encode_qr_extra(is_re, region, Some(val)));
            ed.minibuffer = Some(mb);
            refresh_minibuffer_completions(ed);
        }
        MinibufferMode::QueryReplaceWith => {
            if ed.active_buffer().read_only {
                ed.message("Buffer is read-only");
                return;
            }
            let Some(meta) = extra else { return };
            let (is_re, region, pat) = decode_qr_extra(&meta);
            let pat = pat.unwrap_or_default();
            let pt = match region {
                Some((lo, _)) => lo,
                None => ed.active_buffer().point,
            };
            ed.query_replace = Some(
                QueryReplaceState::new(is_re, pat, val.to_string()).with_region(region),
            );
            advance_qr(ed, pt);
        }
        MinibufferMode::DiredDir => {
            let target = if val.is_empty() { "." } else { val };
            let path = minibuffer::resolve_against(&ed.active_buffer_dir(), target);
            if let Err(e) = ed.open_directory(&path) {
                ed.message(e);
            }
        }
        MinibufferMode::DiredCreateDir => {
            if val.is_empty() {
                return;
            }
            let target = minibuffer::resolve_against(&ed.active_buffer_dir(), val);
            match std::fs::create_dir_all(&target) {
                Ok(()) => {
                    dired_refresh_buffer(ed);
                    ed.message(format!("Created directory {}", target.display()));
                }
                Err(e) => ed.message(format!("mkdir failed: {e}")),
            }
        }
        MinibufferMode::DiredRename => {
            if val.is_empty() {
                return;
            }
            dired_do_rename_or_copy(ed, val, false);
        }
        MinibufferMode::DiredCopy => {
            if val.is_empty() {
                return;
            }
            dired_do_rename_or_copy(ed, val, true);
        }
        MinibufferMode::DiredChmod => {
            let trimmed = val.trim();
            let Ok(mode) = u32::from_str_radix(trimmed, 8) else {
                ed.message(format!("Invalid octal mode: {trimmed}"));
                return;
            };
            let Some(dir) = ed.active_buffer().dired.as_ref().map(|d| d.dir.clone()) else {
                return;
            };
            let targets = dired_target_entries(ed, false);
            let mut count = 0usize;
            for (name, _) in targets {
                let p = dir.join(&name);
                if let Err(e) = crate::dired::set_permissions_mode(&p, mode) {
                    ed.message(format!("chmod {name} failed: {e}"));
                    return;
                }
                count += 1;
            }
            dired_refresh_buffer(ed);
            ed.message(format!("chmod {trimmed} applied to {count} item(s)"));
        }
        MinibufferMode::DiredDeleteConfirm => {
            if !matches!(val.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
                ed.message("Cancelled");
                return;
            }
            let flagged_only = extra.as_deref() == Some("flagged");
            let Some(dir) = ed.active_buffer().dired.as_ref().map(|d| d.dir.clone()) else {
                return;
            };
            let targets = dired_target_entries(ed, flagged_only);
            let trash_override = ed.trash_dir_override.clone();
            let mut deleted = 0usize;
            for (name, is_dir) in targets {
                let p = dir.join(&name);
                if let Err(e) = crate::dired::remove_entry_trash(
                    &p,
                    is_dir,
                    trash_override.as_deref(),
                ) {
                    ed.message(format!("Delete {name} failed: {e}"));
                    dired_refresh_buffer(ed);
                    return;
                }
                deleted += 1;
            }
            dired_refresh_buffer(ed);
            ed.message(format!("Deleted {deleted} item(s)"));
        }
        MinibufferMode::ShellCommand => {
            let cmd = val.trim();
            if cmd.is_empty() {
                return;
            }
            if extra.as_deref() == Some("dired") {
                let Some((commands, dir)) = dired_shell_commands(ed, cmd) else {
                    return;
                };
                let mut text = String::new();
                let mut exit_code = Some(0);
                for one in &commands {
                    match crate::compile::run_shell_command_sync(one, &dir) {
                        Ok(out) => {
                            text.push_str(&out.text);
                            if out.exit_code != Some(0) {
                                exit_code = out.exit_code;
                            }
                        }
                        Err(e) => {
                            ed.message(e);
                            return;
                        }
                    }
                }
                show_shell_output(ed, cmd, text, exit_code);
            } else {
                run_shell_command(ed, cmd, extra.as_deref() == Some("insert"));
            }
        }
        MinibufferMode::AsyncShellCommand => {
            let cmd = val.trim();
            if cmd.is_empty() {
                return;
            }
            if extra.as_deref() == Some("dired") {
                let Some((commands, dir)) = dired_shell_commands(ed, cmd) else {
                    return;
                };
                let joined = commands.join("\n");
                start_compilation_with(ed, &joined, &dir, crate::compile::CompilationKind::AsyncShell);
            } else {
                let dir = ed.active_buffer_dir();
                start_compilation_with(ed, cmd, &dir, crate::compile::CompilationKind::AsyncShell);
            }
        }
        MinibufferMode::VisitTagsTable => {
            let raw = if val.trim().is_empty() { "TAGS" } else { val.trim() };
            let path = minibuffer::resolve_against(&ed.active_buffer_dir(), raw);
            load_tags_file(ed, &path);
        }
        MinibufferMode::FindTag => {
            let name = val.trim();
            if name.is_empty() {
                return;
            }
            find_tag(ed, name);
        }
        MinibufferMode::SelectTag => {
            let Some((file, line)) = val.split_once('\x1f') else {
                return;
            };
            let Ok(line_idx) = line.parse::<usize>() else {
                return;
            };
            let entry = crate::tags::TagEntry {
                name: String::new(),
                file: PathBuf::from(file),
                location: crate::tags::TagLocation::Line(line_idx + 1),
            };
            jump_to_tag(ed, &entry);
        }
        MinibufferMode::CompileCommand => {
            let cmd = val.trim();
            if cmd.is_empty() {
                return;
            }
            let dir = ed.active_buffer_dir();
            start_compilation(ed, cmd, &dir);
        }
        MinibufferMode::GrepFind => {
            let cmd = val.trim();
            if cmd.is_empty() {
                return;
            }
            let dir = ed.active_buffer_dir();
            start_grep(ed, cmd, &dir);
        }
        MinibufferMode::CommentPrefix => {
            let prefix = val.trim().to_string();
            if prefix.is_empty() {
                ed.message("Comment prefix unchanged");
                return;
            }
            ed.active_buffer_mut().comment_prefix = Some(prefix.clone());
            ed.message(format!("Comment prefix set to {prefix}"));
            if extra.as_deref() == Some("comment-dwim") {
                comment_dwim(ed);
            }
        }
        MinibufferMode::InsertSnippet => {
            let trigger = val.trim();
            if trigger.is_empty() {
                return;
            }
            let mode = ed.active_buffer().major_mode;
            let Some(body) = ed.snippets.find(mode, trigger).map(|s| s.body.clone()) else {
                ed.message(format!("No snippet: {trigger}"));
                return;
            };
            if crate::snippet::insert_body(ed.active_buffer_mut(), &body) {
                ed.ensure_active_visible();
            } else {
                ed.message("Buffer is read-only");
            }
        }
        MinibufferMode::FdFind => {
            if val.is_empty() {
                return;
            }
            let path = minibuffer::resolve_against(&ed.active_buffer_dir(), val);
            if let Err(e) = ed.open_file(&path) {
                ed.message(e);
            }
        }
        MinibufferMode::YankHistory => {
            if check_ro(ed) {
                return;
            }
            let text = if val.is_empty() {
                ed.kill_ring.current().unwrap_or_default().to_string()
            } else {
                val.to_string()
            };
            if text.is_empty() {
                return;
            }
            let buf = ed.active_buffer_mut();
            let start = buf.point;
            buf.insert_at_point(&text, false);
            buf.set_mark(start);
            buf.deactivate_mark();
            ed.last_command = Some(CommandId::Yank);
            ed.ensure_active_visible();
        }
    }
}

fn kill_buffer_by_name(ed: &mut Editor, name: &str) {
    let Some(buf) = ed.buffers.iter().find(|b| b.name == name) else {
        ed.message(format!("No buffer named {name}"));
        return;
    };
    if buf.modified {
        let mut mb = crate::minibuffer::Minibuffer::new(
            MinibufferMode::YesNoKillBuffer,
            format!("Buffer {name} modified; kill anyway? (yes/no) "),
            "",
        );
        mb.extra = Some(name.to_string());
        ed.minibuffer = Some(mb);
        refresh_minibuffer_completions(ed);
        return;
    }
    force_kill_buffer(ed, name);
}

fn force_kill_buffer(ed: &mut Editor, name: &str) {
    let Some(idx) = ed.buffers.iter().position(|b| b.name == name) else {
        return;
    };
    let dead_id: BufferId = ed.buffers[idx].id;
    let active_was_dead = ed.active_buffer_id() == dead_id;
    ed.buffers.remove(idx);
    if ed.buffers.is_empty() {
        let id = ed.alloc_buffer_id();
        ed.buffers.push(Buffer::new(id, "*scratch*"));
    }
    let fallback_id = ed.buffers[0].id;
    let mut dead_windows = Vec::new();
    {
        let mut leaves = Vec::new();
        ed.windows.collect_leaves(&mut leaves);
        for w in leaves {
            if w.buffer_id == dead_id {
                dead_windows.push(w.id);
            }
        }
    }
    for wid in dead_windows {
        let Some(fallback) = ed.buffers.iter_mut().find(|b| b.id == fallback_id) else {
            continue;
        };
        let point_pin = fallback.alloc_pin(0);
        let top_pin = fallback.alloc_pin(0);
        if let Some(w) = ed.windows.find_mut(wid) {
            w.buffer_id = fallback_id;
            w.point_pin = point_pin;
            w.top_pin = top_pin;
        }
    }
    if active_was_dead {
        ed.restore_active_point_from_window();
    }
    ed.forget_recent_buffer(dead_id);
    ed.note_active_buffer();
    ed.ensure_active_visible();
}

fn buffer_name_at_line(ed: &mut Editor, line_idx: usize) -> Option<String> {
    let line = ed.active_buffer_mut().text.line_text(line_idx);
    let line_chars: Vec<char> = line.chars().collect();
    let rest = line_chars.get(5..)?;
    ed.buffers
        .iter()
        .filter(|b| {
            let name_chars: Vec<char> = b.name.chars().collect();
            rest.starts_with(&name_chars) && rest.get(name_chars.len()) == Some(&' ')
        })
        .max_by_key(|b| b.name.chars().count())
        .map(|b| b.name.clone())
}

fn buffer_list_quit(ed: &mut Editor) {
    if let Some(id) = ed
        .buffers
        .iter()
        .find(|b| b.major_mode != ModeId::BufferList)
        .map(|b| b.id)
    {
        ed.switch_active_window_to_buffer(id);
    }
}

fn buffer_list_open(ed: &mut Editor) {
    let line_idx = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line(buf.point)
    };
    if line_idx >= 2
        && let Some(name) = buffer_name_at_line(ed, line_idx)
        && let Some(id) = ed.buffers.iter().find(|b| b.name == name).map(|b| b.id)
    {
        ed.switch_active_window_to_buffer(id);
    }
}

fn buffer_list_kill(ed: &mut Editor) {
    let line_idx = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line(buf.point)
    };
    if line_idx >= 2
        && let Some(owned) = buffer_name_at_line(ed, line_idx)
    {
        kill_buffer_by_name(ed, &owned);
        execute(ed, CommandId::ListBuffers, None);
    }
}

// --- Dired & WDired ---

fn move_to_dired_filename(buf: &mut Buffer, line: usize) {
    let max_line = buf.text.line_count().saturating_sub(1);
    let clamped = line.min(max_line);
    let (s, e) = buf.text.line_range(clamped);
    if clamped >= crate::dired::HEADER_LINES {
        let line_text = buf.text.slice(s, e);
        let col = crate::dired::entry_name_col(&line_text).unwrap_or(crate::dired::NAME_COL);
        buf.point = (s + col).min(e);
    } else {
        buf.point = s;
    }
}

fn snap_dired_point_to_filename(ed: &mut Editor) {
    let line = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line(buf.point)
    };
    move_to_dired_filename(ed.active_buffer_mut(), line);
    if let Some(w) = ed.windows.find_mut(ed.active_window) {
        w.goal_col = None;
    }
}

pub fn dired_refresh_buffer(ed: &mut Editor) {
    let id = ed.active_buffer_id();
    refresh_dired_buffer(ed, id, false);
}

/// Refresh one dired buffer, preserving the entry name under point and
/// placing point at the filename column. When `only_if_changed` is true the
/// buffer is left untouched if directory contents and metadata are unchanged.
fn refresh_dired_buffer(ed: &mut Editor, id: BufferId, only_if_changed: bool) -> bool {
    let Some(idx) = ed.buffers.iter().position(|b| b.id == id) else {
        return false;
    };
    if ed.buffers[idx].dired.is_none() {
        return false;
    }

    let cur_line = {
        let buf = &mut ed.buffers[idx];
        buf.text.pos_to_line(buf.point)
    };
    let cur_name = ed.buffers[idx]
        .dired
        .as_ref()
        .and_then(|d| d.entry_at_line(cur_line))
        .map(|e| e.name.clone());

    let result = {
        let Some(state) = ed.buffers[idx].dired.as_mut() else {
            return false;
        };
        if only_if_changed {
            state.refresh_if_changed()
        } else {
            state.refresh().map(|()| true)
        }
    };
    let changed = match result {
        Ok(changed) => changed,
        Err(e) => {
            if !only_if_changed {
                ed.message(format!("Refresh failed: {e}"));
            }
            return false;
        }
    };
    if !changed {
        return false;
    }

    let Some(state) = ed.buffers[idx].dired.as_ref() else {
        return false;
    };
    let text = state.render_text();
    let new_line = cur_name
        .and_then(|n| state.entries.iter().position(|e| e.name == n))
        .map(|i| crate::dired::HEADER_LINES + i)
        .unwrap_or_else(|| cur_line.max(crate::dired::HEADER_LINES));

    let buf = &mut ed.buffers[idx];
    buf.read_only = false;
    buf.set_content(&text);
    buf.read_only = true;
    buf.set_major_mode(ModeId::Dired);
    let max_line = buf.text.line_count().saturating_sub(1);
    let clamped = new_line.min(max_line);
    move_to_dired_filename(buf, clamped);

    if id == ed.active_buffer_id() {
        ed.ensure_active_visible();
    }
    true
}

pub fn dired_auto_revert(ed: &mut Editor) -> bool {
    let ids: Vec<BufferId> = ed
        .buffers
        .iter()
        .filter(|b| b.major_mode == ModeId::Dired && b.dired.is_some())
        .map(|b| b.id)
        .collect();
    let mut changed = false;
    for id in ids {
        if refresh_dired_buffer(ed, id, true) {
            changed = true;
        }
    }
    changed
}

fn dired_current_entry(ed: &mut Editor) -> Option<(String, bool, std::path::PathBuf)> {
    let line = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line(buf.point)
    };
    let dired = ed.active_buffer().dired.as_ref()?;
    let entry = dired.entry_at_line(line)?;
    Some((entry.name.clone(), entry.is_dir, dired.dir.join(&entry.name)))
}

fn dired_target_entries(ed: &mut Editor, flagged_only: bool) -> Vec<(String, bool)> {
    let line = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line(buf.point)
    };
    let Some(dired) = ed.active_buffer().dired.as_ref() else {
        return Vec::new();
    };
    if flagged_only {
        return dired
            .entries
            .iter()
            .filter(|e| {
                e.mark == crate::dired::EntryMark::Deleted
                    && !crate::dired::is_dot_entry(&e.name)
            })
            .map(|e| (e.name.clone(), e.is_dir))
            .collect();
    }
    let marked: Vec<(String, bool)> = dired
        .entries
        .iter()
        .filter(|e| {
            e.mark == crate::dired::EntryMark::Marked
                && !crate::dired::is_dot_entry(&e.name)
        })
        .map(|e| (e.name.clone(), e.is_dir))
        .collect();
    if !marked.is_empty() {
        return marked;
    }
    if let Some(e) = dired.entry_at_line(line)
        && !crate::dired::is_dot_entry(&e.name)
    {
        vec![(e.name.clone(), e.is_dir)]
    } else {
        Vec::new()
    }
}

fn dired_replace_mark_char(
    buf: &mut Buffer,
    line: usize,
    mark: crate::dired::EntryMark,
) {
    let (start, end) = buf.text.line_range(line);
    if start >= end {
        return;
    }
    let new_mark = mark.as_char().to_string();
    if buf.text.slice(start, start + 1) == new_mark {
        return;
    }
    buf.replace_in_place(start, start + 1, &new_mark);
}

fn dired_set_mark_and_move(ed: &mut Editor, mark: crate::dired::EntryMark, delta: isize) {
    let line = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line(buf.point)
    };
    let target_line = if delta < 0 {
        line.saturating_sub(1)
    } else {
        line
    };
    let target_is_dot = ed
        .active_buffer()
        .dired
        .as_ref()
        .and_then(|d| d.entry_at_line(target_line))
        .is_some_and(|e| crate::dired::is_dot_entry(&e.name));
    if target_is_dot && mark != crate::dired::EntryMark::None {
        ed.message("Cannot mark . or ..");
        return;
    }
    {
        let Some(dired) = ed.active_buffer_mut().dired.as_mut() else {
            return;
        };
        let Some(entry) = dired.entry_at_line_mut(target_line) else {
            return;
        };
        entry.mark = mark;
    }
    let buf = ed.active_buffer_mut();
    dired_replace_mark_char(buf, target_line, mark);
    let max_line = buf.text.line_count().saturating_sub(1);
    let next_line = (line as isize + delta)
        .clamp(crate::dired::HEADER_LINES as isize, max_line as isize) as usize;
    move_to_dired_filename(buf, next_line);
    ed.ensure_active_visible();
}

/// Directory of the next dired window (cyclically after the active window),
/// used as the default copy/rename target when dired-dwim-target is enabled.
fn dired_dwim_target_dir(ed: &Editor) -> Option<PathBuf> {
    if !ed.dired_dwim_target {
        return None;
    }
    let mut leaves = Vec::new();
    ed.windows.collect_leaves(&mut leaves);
    if leaves.len() <= 1 {
        return None;
    }
    let active_idx = leaves.iter().position(|w| w.id == ed.active_window)?;
    for step in 1..leaves.len() {
        let w = leaves[(active_idx + step) % leaves.len()];
        if let Some(buf) = ed.buffers.iter().find(|b| b.id == w.buffer_id)
            && let Some(dired) = buf.dired.as_ref()
        {
            return Some(dired.dir.clone());
        }
    }
    None
}

fn dired_dwim_initial_input(ed: &Editor) -> String {
    dired_dwim_target_dir(ed)
        .map(|dir| dir_with_slash(&dir))
        .unwrap_or_default()
}

fn dired_do_rename_or_copy(ed: &mut Editor, target_input: &str, is_copy: bool) {
    let Some(dir) = ed.active_buffer().dired.as_ref().map(|d| d.dir.clone()) else {
        return;
    };
    let targets = dired_target_entries(ed, false);
    if targets.is_empty() {
        ed.message("No file on this line");
        return;
    }
    let expanded = minibuffer::expand_tilde(target_input);
    let dst_base = if Path::new(&expanded).is_absolute() {
        std::path::PathBuf::from(&expanded)
    } else {
        dir.join(&expanded)
    };

    let mut done = 0usize;
    for (name, _) in &targets {
        let src = dir.join(name);
        let dst = if dst_base.is_dir() || targets.len() > 1 {
            dst_base.join(name)
        } else {
            dst_base.clone()
        };
        if dst != src && dst.exists() {
            ed.message(format!(
                "{} {name} failed: target {} already exists",
                if is_copy { "Copy" } else { "Rename" },
                dst.display()
            ));
            return;
        }
        let res = if is_copy {
            crate::dired::copy_recursive(&src, &dst)
        } else {
            std::fs::rename(&src, &dst)
        };
        if let Err(e) = res {
            ed.message(format!(
                "{} {name} failed: {e}",
                if is_copy { "Copy" } else { "Rename" }
            ));
            dired_refresh_buffer(ed);
            return;
        }
        done += 1;
    }
    dired_refresh_buffer(ed);
    ed.message(format!(
        "{} {done} item(s)",
        if is_copy { "Copied" } else { "Renamed" }
    ));
}

fn dired_move_line(ed: &mut Editor, delta: isize) {
    move_vertical(ed, delta);
    snap_dired_point_to_filename(ed);
    ed.ensure_active_visible();
}

fn dired_up_directory(ed: &mut Editor) {
    if let Some(parent) = ed
        .active_buffer()
        .dired
        .as_ref()
        .and_then(|d| d.dir.parent())
        .map(|p| p.to_path_buf())
        && let Err(e) = ed.open_directory(&parent)
    {
        ed.message(e);
    }
}

fn dired_open_current(ed: &mut Editor) {
    if let Some((_, is_dir, path)) = dired_current_entry(ed) {
        let res = if is_dir {
            ed.open_directory(&path)
        } else {
            ed.open_file(&path)
        };
        if let Err(e) = res {
            ed.message(e);
        }
    }
}

fn dired_open_other(ed: &mut Editor) {
    if let Some((_, is_dir, path)) = dired_current_entry(ed) {
        let mut ids = Vec::new();
        ed.windows.collect_ids(&mut ids);
        if ids.len() == 1 {
            execute(ed, CommandId::SplitWindowRight, None);
        }
        execute(ed, CommandId::OtherWindow, None);
        let res = if is_dir {
            ed.open_directory(&path)
        } else {
            ed.open_file(&path)
        };
        if let Err(e) = res {
            ed.message(e);
        }
    }
}

fn dired_unmark_all(ed: &mut Editor) {
    let changes: Vec<(usize, crate::dired::EntryMark)> = {
        let Some(dired) = ed.active_buffer_mut().dired.as_mut() else {
            return;
        };
        dired
            .entries
            .iter_mut()
            .enumerate()
            .filter_map(|(idx, e)| {
                if e.mark == crate::dired::EntryMark::None {
                    None
                } else {
                    e.mark = crate::dired::EntryMark::None;
                    Some((crate::dired::HEADER_LINES + idx, e.mark))
                }
            })
            .collect()
    };
    let buf = ed.active_buffer_mut();
    for (line, mark) in changes {
        dired_replace_mark_char(buf, line, mark);
    }
    ed.message("All marks removed");
}

fn dired_toggle_marks(ed: &mut Editor) {
    let changes: Vec<(usize, crate::dired::EntryMark)> = {
        let Some(dired) = ed.active_buffer_mut().dired.as_mut() else {
            return;
        };
        dired
            .entries
            .iter_mut()
            .enumerate()
            .filter_map(|(idx, e)| {
                let new_mark = match e.mark {
                    crate::dired::EntryMark::Marked => crate::dired::EntryMark::None,
                    crate::dired::EntryMark::None => crate::dired::EntryMark::Marked,
                    crate::dired::EntryMark::Deleted => crate::dired::EntryMark::Deleted,
                };
                if new_mark == e.mark {
                    None
                } else {
                    e.mark = new_mark;
                    Some((crate::dired::HEADER_LINES + idx, new_mark))
                }
            })
            .collect()
    };
    let buf = ed.active_buffer_mut();
    for (line, mark) in changes {
        dired_replace_mark_char(buf, line, mark);
    }
}

fn dired_delete_prompt(ed: &mut Editor, flagged: bool) {
    let targets = dired_target_entries(ed, flagged);
    if targets.is_empty() {
        if flagged {
            ed.message("No files flagged for deletion");
        } else {
            ed.message("No file on this line");
        }
        return;
    }
    let prompt = if flagged {
        format!("Delete {} flagged item(s)? (yes/no) ", targets.len())
    } else {
        format!("Delete {} item(s)? (yes/no) ", targets.len())
    };
    let mut mb = crate::minibuffer::Minibuffer::new(
        MinibufferMode::DiredDeleteConfirm,
        prompt,
        "",
    );
    mb.extra = Some(if flagged { "flagged" } else { "marked" }.to_string());
    ed.minibuffer = Some(mb);
    refresh_minibuffer_completions(ed);
}

fn dired_rename_prompt(ed: &mut Editor) {
    let targets = dired_target_entries(ed, false);
    if targets.is_empty() {
        ed.message("No file on this line");
        return;
    }
    let prompt = if targets.len() == 1 {
        format!("Rename {} to: ", targets[0].0)
    } else {
        format!("Rename {} marked items to dir: ", targets.len())
    };
    let initial = dired_dwim_initial_input(ed);
    ed.open_minibuffer(MinibufferMode::DiredRename, prompt, &initial);
}

fn dired_copy_prompt(ed: &mut Editor) {
    let targets = dired_target_entries(ed, false);
    if targets.is_empty() {
        ed.message("No file on this line");
        return;
    }
    let prompt = if targets.len() == 1 {
        format!("Copy {} to: ", targets[0].0)
    } else {
        format!("Copy {} marked items to dir: ", targets.len())
    };
    let initial = dired_dwim_initial_input(ed);
    ed.open_minibuffer(MinibufferMode::DiredCopy, prompt, &initial);
}

fn dired_chmod_prompt(ed: &mut Editor) {
    let targets = dired_target_entries(ed, false);
    if targets.is_empty() {
        ed.message("No file on this line");
        return;
    }
    ed.open_minibuffer(MinibufferMode::DiredChmod, "Change mode (octal): ", "");
}

fn dired_sort_next(ed: &mut Editor) {
    let label = {
        let Some(dired) = ed.active_buffer_mut().dired.as_mut() else {
            return;
        };
        dired.sort_by = dired.sort_by.next();
        dired.sort_by.label()
    };
    dired_refresh_buffer(ed);
    ed.message(format!("Sorted by {label}"));
}

fn dired_toggle_dotfiles(ed: &mut Editor) {
    let showing = {
        let Some(dired) = ed.active_buffer_mut().dired.as_mut() else {
            return;
        };
        dired.show_dotfiles = !dired.show_dotfiles;
        dired.show_dotfiles
    };
    dired_refresh_buffer(ed);
    ed.message(if showing {
        "Showing dotfiles"
    } else {
        "Hiding dotfiles"
    });
}

fn dired_copy_name(ed: &mut Editor) {
    let targets = dired_target_entries(ed, false);
    if !targets.is_empty() {
        let names: Vec<String> = targets.into_iter().map(|(n, _)| n).collect();
        let joined = names.join(" ");
        ed.push_kill(joined.clone(), false, false);
        ed.message(joined);
    }
}

fn dired_quit(ed: &mut Editor) {
    if let Some(id) = ed
        .buffers
        .iter()
        .find(|b| b.major_mode != ModeId::Dired && b.major_mode != ModeId::Wdired)
        .map(|b| b.id)
    {
        ed.switch_active_window_to_buffer(id);
    }
}

fn enter_wdired(ed: &mut Editor) {
    let orig_text = ed.active_buffer().text.to_string();
    let Some(dired) = ed.active_buffer_mut().dired.as_mut() else {
        ed.message("Not in a dired buffer");
        return;
    };
    if dired.wdired.is_some() {
        ed.message("Already in wdired mode");
        return;
    }
    dired.wdired = Some(dired.snapshot_for_wdired(orig_text));
    let buf = ed.active_buffer_mut();
    buf.set_major_mode(ModeId::Wdired);
    buf.read_only = false;
    buf.modified = false;
    ed.message("WDired: edit filenames/perms/symlinks, C-c C-c to commit, C-c C-k to abort");
}

fn finish_wdired(ed: &mut Editor) {
    let lines: Vec<String> = ed
        .active_buffer()
        .text
        .to_string()
        .split('\n')
        .map(String::from)
        .collect();

    let (dir, snapshot) = {
        let Some(dired) = ed.active_buffer().dired.as_ref() else {
            return;
        };
        let Some(wd) = dired.wdired.as_ref() else {
            return;
        };
        (dired.dir.clone(), wd.snapshot.clone())
    };

    match crate::dired::apply_wdired_changes(&dir, &snapshot, &lines) {
        Ok(summary) => {
            if let Some(dired) = ed.active_buffer_mut().dired.as_mut() {
                dired.wdired = None;
            }
            ed.active_buffer_mut().set_major_mode(ModeId::Dired);
            dired_refresh_buffer(ed);
            ed.message(format!(
                "WDired: {} renamed, {} chmod, {} symlink updated",
                summary.renamed, summary.chmod_changed, summary.symlinks_changed
            ));
        }
        Err(err) => {
            ed.message(err);
        }
    }
}

fn abort_wdired(ed: &mut Editor) {
    let orig = ed
        .active_buffer_mut()
        .dired
        .as_mut()
        .and_then(|d| d.wdired.take())
        .map(|w| w.original_buffer_text);
    if let Some(text) = orig {
        let buf = ed.active_buffer_mut();
        buf.set_major_mode(ModeId::Dired);
        buf.set_content(&text);
        buf.read_only = true;
        ed.message("WDired aborted");
    }
}

// --- Join line ---

/// Join `line` with the previous line at `point`, returning the mapped point
/// in the joined line. Returns `None` at the beginning of the buffer.
fn join_line_at(buf: &mut Buffer, line: usize, point: usize) -> Option<usize> {
    if line == 0 || line >= buf.text.line_count() {
        return None;
    }
    let (pls, ple) = buf.text.line_range(line - 1);
    let (cls, cle) = buf.text.line_range(line);
    let mut prev_end = ple;
    while prev_end > pls && matches!(buf.text.char_before(prev_end), Some(' ' | '\t')) {
        prev_end -= 1;
    }
    let mut curr_start = cls;
    while curr_start < cle && matches!(buf.text.char_at(curr_start), Some(' ' | '\t')) {
        curr_start += 1;
    }
    let left = prev_end > pls;
    let right = curr_start < cle;
    let deleted = curr_start - prev_end;
    let need_space = left && right;
    if deleted > 0 {
        buf.delete(prev_end, curr_start);
    }
    let inserted = if need_space {
        buf.insert(prev_end, " ", false);
        1
    } else {
        0
    };
    let new_point = if point >= curr_start {
        point - deleted + inserted
    } else if point > prev_end {
        prev_end + inserted
    } else {
        point
    };
    Some(new_point)
}

fn join_lines_in_region(buf: &mut Buffer, lo: usize, hi: usize) -> Option<usize> {
    let total_lines = buf.text.line_count();
    let start_line = buf.text.pos_to_line(lo);
    let mut end_line = buf.text.pos_to_line(hi).min(total_lines.saturating_sub(1));
    if end_line > start_line && hi == buf.text.line_start(end_line) {
        end_line -= 1;
    }
    let start_col = lo.saturating_sub(buf.text.line_start(start_line));
    for line in (start_line + 1..=end_line).rev() {
        join_line_at(buf, line, buf.text.line_start(line));
    }
    let line = start_line.min(buf.text.line_count().saturating_sub(1));
    let (ls, le) = buf.text.line_range(line);
    Some((ls + start_col).min(le))
}

fn join_line(ed: &mut Editor) {
    if check_ro(ed) {
        return;
    }
    if let Some((lo, hi)) = ed.active_buffer().active_region().filter(|(l, h)| l < h) {
        let new_point = {
            let buf = ed.active_buffer_mut();
            let point = join_lines_in_region(buf, lo, hi);
            buf.deactivate_mark();
            buf.mark = None;
            point
        };
        if let Some(point) = new_point {
            ed.active_buffer_mut().point = point;
        }
        ed.ensure_active_visible();
        return;
    }
    let mut at_start = false;
    {
        let buf = ed.active_buffer_mut();
        let point = buf.point;
        let line = buf.text.pos_to_line(point);
        match join_line_at(buf, line, point) {
            Some(new_point) => buf.point = new_point,
            None => at_start = true,
        }
    }
    if at_start {
        ed.message("Beginning of buffer");
    } else {
        ed.ensure_active_visible();
    }
}

// --- Tags ---

fn load_tags_file(ed: &mut Editor, path: &Path) {
    match crate::tags::TagTable::load(path) {
        Ok(table) => {
            let count = table.len();
            ed.tags = Some(table);
            ed.message(format!("Loaded {count} tags from {}", path.display()));
        }
        Err(e) => ed.message(format!("Failed to load tags {}: {e}", path.display())),
    }
}

fn generate_tags(ed: &mut Editor) {
    let dir = ed.active_buffer_dir();
    let output = std::process::Command::new("ctags")
        .args(["-e", "-R", "."])
        .current_dir(&dir)
        .output();
    match output {
        Ok(out) if out.status.success() => {
            let path = dir.join("TAGS");
            load_tags_file(ed, &path);
        }
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr);
            ed.message(format!("ctags failed: {}", err.trim()));
        }
        Err(e) => ed.message(format!("Failed to run ctags: {e}")),
    }
}

fn tag_symbol_at_point(ed: &Editor) -> String {
    let buf = ed.active_buffer();
    let point = buf.point.min(buf.text.len_chars());
    let line = buf.text.pos_to_line(point);
    let (ls, le) = buf.text.line_range(line);
    let text = buf.text.slice(ls, le);
    let col = point.saturating_sub(ls).min(text.chars().count());
    let chars: Vec<char> = text.chars().collect();
    let is_symbol = |ch: char| ch.is_alphanumeric() || ch == '_' || ch == '$';
    let mut start = col.min(chars.len());
    while start > 0 && is_symbol(chars[start - 1]) {
        start -= 1;
    }
    let mut end = col.min(chars.len());
    while end < chars.len() && is_symbol(chars[end]) {
        end += 1;
    }
    chars[start..end].iter().collect()
}

fn find_tag(ed: &mut Editor, name: &str) {
    let Some(tags) = ed.tags.as_ref() else {
        ed.message("No tags table loaded (use M-x visit-tags-table or generate-tags)");
        return;
    };
    let matches: Vec<crate::tags::TagEntry> = tags.exact(name).to_vec();
    if matches.is_empty() {
        ed.message(format!("No tag found: {name}"));
        return;
    }
    if matches.len() == 1 {
        jump_to_tag(ed, &matches[0]);
        return;
    }
    let items: Vec<minibuffer::CompletionCandidate> = matches
        .iter()
        .map(|entry| {
            let line = entry.resolve_line();
            minibuffer::CompletionCandidate {
                display: format!("{}:{}", entry.file.display(), line + 1),
                value: format!("{}\x1f{}", entry.file.display(), line),
            }
        })
        .collect();
    ed.open_minibuffer(
        MinibufferMode::SelectTag,
        format!("Find tag {name}: "),
        "",
    );
    if let Some(m) = ed.minibuffer.as_mut() {
        m.source_candidates = items;
    }
    refresh_minibuffer_completions(ed);
}

fn jump_to_tag(ed: &mut Editor, entry: &crate::tags::TagEntry) {
    let line = entry.resolve_line();
    let origin = (ed.active_buffer_id(), ed.active_buffer().point);
    ed.tag_mark_stack.push(origin);
    match ed.open_file(&entry.file) {
        Ok(_) => {
            let buf = ed.active_buffer_mut();
            let total = buf.text.line_count();
            if total > 0 {
                let target = line.min(total - 1);
                buf.point = buf.text.line_start(target);
            }
            ed.ensure_active_visible();
            ed.message(format!("{}:{}", entry.file.display(), line + 1));
        }
        Err(e) => {
            ed.tag_mark_stack.pop();
            ed.message(format!("Failed to open tag file: {e}"));
        }
    }
}

fn pop_tag_mark(ed: &mut Editor) {
    let Some((buffer_id, point)) = ed.tag_mark_stack.pop() else {
        ed.message("No tag mark");
        return;
    };
    if ed.buffers.iter().all(|b| b.id != buffer_id) {
        ed.message("Tag mark buffer no longer exists");
        return;
    }
    ed.switch_active_window_to_buffer(buffer_id);
    {
        let buf = ed.active_buffer_mut();
        let max = buf.text.len_chars();
        buf.point = point.min(max);
    }
    ed.ensure_active_visible();
}

// --- Compilation Mode ---

pub fn start_compilation(ed: &mut Editor, command: &str, dir: &Path) {
    start_compilation_with(ed, command, dir, crate::compile::CompilationKind::Compile);
}

pub fn start_grep(ed: &mut Editor, command: &str, dir: &Path) {
    start_compilation_with(ed, command, dir, crate::compile::CompilationKind::Grep);
}

fn start_compilation_with(
    ed: &mut Editor,
    command: &str,
    dir: &Path,
    kind: crate::compile::CompilationKind,
) {
    if let Some(old) = ed.compilation.as_mut()
        && let Some(proc) = old.proc.take()
    {
        proc.kill();
    }

    let header = format!(
        "-*- mode: compilation; default-directory: \"{}\" -*-\n{}: {command}\n\n",
        dir.display(),
        kind.started_label()
    );
    let buf_id = ed.get_or_create_special_buffer(kind.buffer_name(), ModeId::Compilation, &header);
    ed.switch_active_window_to_buffer(buf_id);

    let mut state = crate::compile::CompilationState::new(command.to_string(), dir.to_path_buf());
    state.kind = kind;
    match crate::compile::spawn_compilation(command, dir) {
        Ok(proc) => {
            state.running = true;
            state.proc = Some(proc);
            ed.compilation = Some(state);
            ed.message(format!("{}: {command}", kind.running_label()));
        }
        Err(e) => {
            ed.compilation = Some(state);
            let label = if kind.parses_diagnostics() {
                "Compilation error"
            } else {
                "Shell error"
            };
            append_compilation_line(ed, &format!("{label}: {e}\n"));
            ed.message(e);
        }
    }
}

fn open_dired_shell_prompt(ed: &mut Editor, asynchronous: bool) {
    if ed.active_buffer().dired.is_none() {
        ed.message("Not a dired buffer");
        return;
    }
    let mode = if asynchronous {
        MinibufferMode::AsyncShellCommand
    } else {
        MinibufferMode::ShellCommand
    };
    ed.open_minibuffer(mode, "Shell command: ", "");
    if let Some(m) = ed.minibuffer.as_mut() {
        m.extra = Some("dired".to_string());
    }
}

fn dired_shell_commands(ed: &mut Editor, template: &str) -> Option<(Vec<String>, PathBuf)> {
    let dir = ed.active_buffer().dired.as_ref()?.dir.clone();
    let targets = dired_target_entries(ed, false);
    if targets.is_empty() {
        ed.message("No file on this line");
        return None;
    }
    if template.contains('*') || template.contains('?') {
        let all = targets
            .iter()
            .map(|(name, _)| crate::compile::shell_quote(name))
            .collect::<Vec<_>>()
            .join(" ");
        let current = dired_current_entry(ed)
            .map(|(name, _, _)| crate::compile::shell_quote(&name))
            .unwrap_or_default();
        let mut out = String::new();
        for ch in template.chars() {
            match ch {
                '*' => out.push_str(&all),
                '?' => out.push_str(&current),
                other => out.push(other),
            }
        }
        Some((vec![out], dir))
    } else {
        let commands = targets
            .iter()
            .map(|(name, _)| {
                format!("{template} {}", crate::compile::shell_quote(name))
            })
            .collect();
        Some((commands, dir))
    }
}

fn run_shell_command(ed: &mut Editor, command: &str, insert: bool) {
    let dir = ed.active_buffer_dir();
    match crate::compile::run_shell_command_sync(command, &dir) {
        Ok(out) => {
            if insert {
                if ed.active_buffer().read_only {
                    ed.message("Buffer is read-only");
                    return;
                }
                if !out.text.is_empty() {
                    ed.active_buffer_mut().undo.break_undo_chain();
                    ed.active_buffer_mut().undo.push_boundary();
                    ed.active_buffer_mut().insert_at_point(&out.text, false);
                    ed.active_buffer_mut().deactivate_mark();
                    ed.ensure_active_visible();
                }
                if out.exit_code == Some(0) {
                    ed.message(format!("Inserted {} bytes", out.text.len()));
                } else {
                    ed.message(format!("Shell command exited with code {:?}", out.exit_code));
                }
            } else {
                show_shell_output(ed, command, out.text, out.exit_code);
            }
        }
        Err(e) => ed.message(e),
    }
}

fn show_shell_output(
    ed: &mut Editor,
    command: &str,
    text: String,
    exit_code: Option<i32>,
) {
    let trimmed = text.trim_end_matches('\n');
    let line_count = trimmed.lines().count();
    if line_count == 0 {
        ed.message(match exit_code {
            Some(0) | None => "Shell command finished".to_string(),
            Some(c) => format!("Shell command exited with code {c}"),
        });
    } else if line_count == 1 && exit_code == Some(0) {
        ed.message(trimmed.trim().to_string());
    } else {
        let mut content = format!("$ {command}\n{text}");
        if exit_code != Some(0) {
            match exit_code {
                Some(c) => content.push_str(&format!("\n[exit code {c}]\n")),
                None => content.push_str("\n[terminated by signal]\n"),
            }
        }
        ed.show_special_buffer("*Shell Command Output*", ModeId::Text, &content);
        ed.message(if exit_code == Some(0) {
            "Shell command output".to_string()
        } else {
            format!("Shell command exited with code {:?}", exit_code)
        });
    }
}

pub fn poll_compilation(ed: &mut Editor) -> bool {
    let mut changed = false;
    let mut lines = Vec::new();
    let mut finished: Option<Option<i32>> = None;
    let mut spawn_err: Option<String> = None;

    if let Some(comp) = ed.compilation.as_mut()
        && let Some(proc) = comp.proc.as_ref()
    {
        while let Ok(msg) = proc.rx.try_recv() {
            match msg {
                crate::compile::CompilationMsg::Line(l) => lines.push(l),
                crate::compile::CompilationMsg::Finished(code) => {
                    finished = Some(code);
                    break;
                }
                crate::compile::CompilationMsg::SpawnError(e) => {
                    spawn_err = Some(e);
                    break;
                }
            }
        }
    }

    if !lines.is_empty() {
        let dir = ed
            .compilation
            .as_ref()
            .map(|c| c.dir.clone())
            .unwrap_or_default();
        for l in lines {
            let (clean, spans) = match ed.compilation.as_mut() {
                Some(comp) => {
                    let parsed = comp.ansi_parser.parse_line(&l);
                    comp.ansi_state = comp.ansi_parser.style();
                    parsed
                }
                None => (l, Vec::new()),
            };
            let buf_line = append_compilation_line(ed, &clean);
            if !spans.is_empty()
                && let Some(comp) = ed.compilation.as_mut()
            {
                comp.ansi_lines.insert(buf_line, spans);
            }
            let parses_diagnostics = ed
                .compilation
                .as_ref()
                .is_some_and(|c| c.kind.parses_diagnostics());
            if parses_diagnostics
                && let Some(err) = crate::compile::parse_diagnostic_line(&clean, buf_line, &dir)
                && let Some(comp) = ed.compilation.as_mut()
            {
                comp.errors.push(err);
            }
        }
        changed = true;
    }

    if let Some(code) = finished {
        let kind = ed
            .compilation
            .as_ref()
            .map(|c| c.kind)
            .unwrap_or(crate::compile::CompilationKind::Compile);
        if let Some(comp) = ed.compilation.as_mut() {
            comp.running = false;
            comp.exit_code = code;
            comp.proc = None;
        }
        let status_line = match (kind, code) {
            (crate::compile::CompilationKind::Compile, Some(0)) => {
                "\nCompilation finished\n".to_string()
            }
            (crate::compile::CompilationKind::Compile, Some(c)) => {
                format!("\nCompilation exited abnormally with code {c}\n")
            }
            (crate::compile::CompilationKind::Compile, None) => {
                "\nCompilation terminated by signal\n".to_string()
            }
            (crate::compile::CompilationKind::Grep, Some(0)) => "\nGrep finished\n".to_string(),
            (crate::compile::CompilationKind::Grep, Some(1)) => {
                "\nGrep finished with no matches\n".to_string()
            }
            (crate::compile::CompilationKind::Grep, Some(c)) => {
                format!("\nGrep exited abnormally with code {c}\n")
            }
            (crate::compile::CompilationKind::Grep, None) => {
                "\nGrep terminated by signal\n".to_string()
            }
            (_, Some(0)) => "\nShell command finished\n".to_string(),
            (_, Some(c)) => {
                format!("\nShell command exited abnormally with code {c}\n")
            }
            (_, None) => "\nShell command terminated by signal\n".to_string(),
        };
        append_compilation_line(ed, &status_line);
        ed.message(status_line.trim().to_string());
        changed = true;
    }

    if let Some(err) = spawn_err {
        if let Some(comp) = ed.compilation.as_mut() {
            comp.running = false;
            comp.proc = None;
        }
        append_compilation_line(ed, &format!("\nCompilation exited abnormally: {err}"));
        ed.message(format!("Compilation failed: {err}"));
        changed = true;
    }

    changed
}

fn append_compilation_line(ed: &mut Editor, text: &str) -> usize {
    let text = text.trim_end_matches('\n');
    let buf_name = ed
        .compilation
        .as_ref()
        .map(|c| c.kind.buffer_name())
        .unwrap_or("*compilation*");
    let Some(buf) = ed.buffers.iter_mut().find(|b| b.name == buf_name) else {
        return 0;
    };
    let end = buf.text.len_chars();
    let needs_separator = !text.is_empty() && end > 0 && buf.text.char_before(end) != Some('\n');
    let separator_len = usize::from(needs_separator);
    if needs_separator {
        buf.append_unrecorded("\n");
    }
    let line_start = end + separator_len;
    if !text.is_empty() {
        buf.append_unrecorded(text);
    }
    let line_idx = buf.text.pos_to_line(line_start);
    buf.modified = false;
    line_idx
}

fn select_compilation_error(
    ed: &mut Editor,
    delta: isize,
) -> Option<crate::compile::CompilationError> {
    let comp = ed.compilation.as_mut()?;
    if comp.errors.is_empty() {
        return None;
    }
    let len = comp.errors.len() as isize;
    let next_idx = match comp.current_error {
        None => {
            if delta >= 0 {
                0
            } else {
                (len - 1) as usize
            }
        }
        Some(cur) => ((cur as isize + delta).rem_euclid(len)) as usize,
    };
    comp.current_error = Some(next_idx);
    Some(comp.errors[next_idx].clone())
}

fn jump_to_compilation_error(ed: &mut Editor, delta: isize) {
    if ed.compilation.is_none() {
        ed.message("No compilation buffer");
        return;
    }
    let Some(target) = select_compilation_error(ed, delta) else {
        ed.message("No errors found");
        return;
    };
    visit_compilation_error(ed, &target);
}

fn move_to_compilation_error_in_buffer(ed: &mut Editor, delta: isize) {
    if ed.compilation.is_none() {
        ed.message("No compilation buffer");
        return;
    }
    let Some(target) = select_compilation_error(ed, delta) else {
        ed.message("No errors found");
        return;
    };
    let buf = ed.active_buffer_mut();
    let max_line = buf.text.line_count().saturating_sub(1);
    let line = target.buf_line.min(max_line);
    buf.point = buf.text.line_col_to_pos(line, 0);
    ed.ensure_active_visible();
}

fn visit_compilation_error(ed: &mut Editor, err: &crate::compile::CompilationError) {
    if !err.file.exists() {
        ed.message(format!("File not found: {}", err.file.display()));
        return;
    }
    let mut ids = Vec::new();
    ed.windows.collect_ids(&mut ids);
    if ids.len() > 1 && ed.active_buffer().major_mode == ModeId::Compilation {
        execute(ed, CommandId::OtherWindow, None);
    }
    if let Err(e) = ed.open_file(&err.file) {
        ed.message(e);
        return;
    }
    let buf = ed.active_buffer_mut();
    let max_line = buf.text.line_count().saturating_sub(1);
    let line = err.line.saturating_sub(1).min(max_line);
    let col = err.col.saturating_sub(1);
    buf.point = buf.text.line_col_to_pos(line, col);
    ed.ensure_active_visible();
}

fn compilation_goto_error(ed: &mut Editor) {
    let line = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line(buf.point)
    };
    let found = ed.compilation.as_ref().and_then(|c| {
        c.errors
            .iter()
            .enumerate()
            .find(|(_, e)| e.buf_line == line)
            .map(|(i, e)| (i, e.clone()))
    });
    if let Some((idx, err)) = found {
        if let Some(c) = ed.compilation.as_mut() {
            c.current_error = Some(idx);
        }
        visit_compilation_error(ed, &err);
    } else {
        ed.message("No error on this line");
    }
}

fn compilation_quit(ed: &mut Editor) {
    if let Some(id) = ed
        .buffers
        .iter()
        .find(|b| b.major_mode != ModeId::Compilation)
        .map(|b| b.id)
    {
        ed.switch_active_window_to_buffer(id);
    }
}
