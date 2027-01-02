use std::collections::HashSet;

use crate::buffer::{Buffer, BufferId};
use crate::editor::Editor;
use crate::keymap::{CommandId, Key, KeyStroke};
use crate::minibuffer::{CompletionCandidate, complete_path_fido, rotated_index};

const MAX_SCAN_CHARS: usize = 2_000_000;
const AUTO_SCAN_CHARS: usize = 64 * 1024;
const MAX_CANDIDATES: usize = 200;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionContext {
    pub start: usize,
    pub prefix: String,
    pub path_like: bool,
}

#[derive(Debug, Clone)]
pub struct CompletionPopup {
    pub buffer_id: BufferId,
    pub start: usize,
    pub end: usize,
    pub path_like: bool,
    pub candidates: Vec<CompletionCandidate>,
    pub selected_idx: usize,
}

impl CompletionPopup {
    pub fn selected(&self) -> Option<&CompletionCandidate> {
        self.candidates.get(self.selected_idx)
    }

    pub fn select_next(&mut self) {
        self.selected_idx = rotated_index(self.selected_idx, self.candidates.len(), true);
    }

    pub fn select_prev(&mut self) {
        self.selected_idx = rotated_index(self.selected_idx, self.candidates.len(), false);
    }
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

fn is_path_token_char(ch: char) -> bool {
    !ch.is_whitespace()
        && !matches!(
            ch,
            '"' | '\''
                | '('
                | ')'
                | '['
                | ']'
                | '{'
                | '}'
                | '<'
                | '>'
                | ','
                | ';'
                | '='
                | '|'
                | '&'
                | '`'
        )
}

fn is_path_like(token: &str) -> bool {
    if token.starts_with("//") || token.starts_with("/*") {
        return false;
    }
    token.contains('/') || token.starts_with('.') || token.starts_with('~')
}

/// Find the completion context immediately before `point`.
pub fn context_at(buf: &mut Buffer, point: usize) -> Option<CompletionContext> {
    let len = buf.text.len_chars();
    let point = point.min(len);
    let line = buf.text.pos_to_line(point);
    let (line_start, _) = buf.text.line_range(line);

    let mut path_start = point;
    while path_start > line_start {
        let Some(ch) = buf.text.char_before(path_start) else {
            break;
        };
        if !is_path_token_char(ch) {
            break;
        }
        path_start -= 1;
    }
    if path_start < point {
        let path_token = buf.text.slice(path_start, point);
        if is_path_like(&path_token) {
            return Some(CompletionContext {
                start: path_start,
                prefix: path_token,
                path_like: true,
            });
        }
    }

    let mut word_start = point;
    while word_start > line_start {
        let Some(ch) = buf.text.char_before(word_start) else {
            break;
        };
        if !is_word_char(ch) {
            break;
        }
        word_start -= 1;
    }
    if word_start == point {
        return None;
    }
    let prefix = buf.text.slice(word_start, point);
    Some(CompletionContext {
        start: word_start,
        prefix,
        path_like: false,
    })
}

fn ordered_buffer_ids(ed: &Editor) -> Vec<BufferId> {
    let active = ed.active_buffer_id();
    let mut ids = vec![active];
    for &id in &ed.recent_buffers {
        if !ids.contains(&id) && ed.buffers.iter().any(|b| b.id == id) {
            ids.push(id);
        }
    }
    for buf in &ed.buffers {
        if !ids.contains(&buf.id) {
            ids.push(buf.id);
        }
    }
    ids
}

fn collect_dabbrev(
    ed: &Editor,
    prefix: &str,
    out: &mut Vec<CompletionCandidate>,
    seen: &mut HashSet<String>,
    manual: bool,
) {
    let prefix_lower = prefix.to_lowercase();
    let active_id = ed.active_buffer_id();
    let active_point = ed.active_buffer().point;
    let mut scanned = 0usize;
    let ids = ordered_buffer_ids(ed);
    let ids_to_scan = if manual { &ids[..] } else { &ids[..ids.len().min(1)] };
    let mut word = String::new();
    'buffers: for &id in ids_to_scan {
        let Some(buf) = ed.buffers.iter().find(|b| b.id == id) else {
            continue;
        };
        let remaining = if manual {
            MAX_SCAN_CHARS.saturating_sub(scanned)
        } else {
            AUTO_SCAN_CHARS
        };
        if remaining == 0 || out.len() >= MAX_CANDIDATES {
            break;
        }
        let is_active = id == active_id;
        word.clear();
        let len = buf.text.len_chars();
        let (scan_start, scan_end) = if manual {
            (0, remaining.min(len))
        } else {
            // Automatic completion only needs a bounded window around point
            // in the current buffer.
            let center = active_point.min(len);
            let start = center.saturating_sub(remaining / 2);
            let end = center.saturating_add(remaining / 2).min(len);
            (start, end)
        };
        if scan_start >= scan_end {
            continue;
        }
        let mut consider = |word: &str, start: usize, end: usize| -> bool {
            if word.is_empty() {
                return false;
            }
            if is_active && active_point >= start && active_point <= end {
                return false;
            }
            let matches = if prefix_lower.is_ascii() && word.is_ascii() {
                word.len() > prefix_lower.len()
                    && word.as_bytes()[..prefix_lower.len()]
                        .eq_ignore_ascii_case(prefix_lower.as_bytes())
            } else {
                let lower = word.to_lowercase();
                lower != prefix_lower && lower.starts_with(&prefix_lower)
            };
            if !matches {
                return false;
            }
            if seen.insert(word.to_string()) {
                out.push(CompletionCandidate::same(word.to_string()));
                return out.len() >= MAX_CANDIDATES;
            }
            false
        };
        let mut word_start = scan_start;
        for (offset, ch) in buf.text.chars_in_range(scan_start, scan_end).enumerate() {
            let char_pos = scan_start + offset;
            if is_word_char(ch) {
                if word.is_empty() {
                    word_start = char_pos;
                }
                word.push(ch);
            } else if !word.is_empty() {
                let done = consider(&word, word_start, char_pos);
                word.clear();
                if done {
                    break 'buffers;
                }
            }
        }
        if !word.is_empty() {
            let done = consider(&word, word_start, scan_end);
            word.clear();
            if done {
                break 'buffers;
            }
        }
        scanned += scan_end - scan_start;
    }
}

/// Gather completion candidates for `ctx` from the active editor state.
/// Manual completion scans all open buffers; automatic completion scans only
/// the active buffer around point.
pub fn candidates_for(ed: &Editor, ctx: &CompletionContext, manual: bool) -> Vec<CompletionCandidate> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    if ctx.path_like {
        let base_dir = ed.active_buffer_dir();
        for cand in complete_path_fido(&ctx.prefix, &base_dir, false, false) {
            if seen.insert(cand.value.clone()) {
                out.push(cand);
                if out.len() >= MAX_CANDIDATES {
                    break;
                }
            }
        }
        return out;
    }

    for kw in ed.active_buffer().major_mode.keywords() {
        if kw.starts_with(&ctx.prefix) && seen.insert((*kw).to_string()) {
            out.push(CompletionCandidate::same(*kw));
            if out.len() >= MAX_CANDIDATES {
                return out;
            }
        }
    }
    if let Some(tags) = &ed.tags {
        for name in tags.names_with_prefix(&ctx.prefix, MAX_CANDIDATES) {
            if seen.insert(name.clone()) {
                out.push(CompletionCandidate::same(name));
                if out.len() >= MAX_CANDIDATES {
                    return out;
                }
            }
        }
    }
    collect_dabbrev(ed, &ctx.prefix, &mut out, &mut seen, manual);
    out
}

/// Whether completion is allowed in the current buffer/state.
pub fn can_complete(ed: &Editor) -> bool {
    if ed.minibuffer.is_some() || ed.isearch.is_some() || ed.query_replace.is_some() {
        return false;
    }
    let buf = ed.active_buffer();
    if buf.read_only {
        return false;
    }
    buf.major_mode.is_editable_text()
}

fn auto_threshold_allows(ctx: &CompletionContext) -> bool {
    if ctx.path_like {
        !ctx.prefix.is_empty()
    } else {
        ctx.prefix.chars().count() >= 2
    }
}

fn build_popup(
    ed: &mut Editor,
    manual: bool,
    previous_selected: Option<String>,
) -> Option<CompletionPopup> {
    if !can_complete(ed) {
        return None;
    }
    let (buffer_id, point, ctx, next_char) = {
        let buf = ed.active_buffer_mut();
        let point = buf.point.min(buf.text.len_chars());
        let ctx = context_at(buf, point)?;
        let next_char = buf.text.char_at(point);
        (buf.id, point, ctx, next_char)
    };
    if !manual && !auto_threshold_allows(&ctx) {
        return None;
    }
    if !manual {
        let continuing = match next_char {
            Some(ch) if ctx.path_like => is_path_token_char(ch),
            Some(ch) => is_word_char(ch),
            None => false,
        };
        if continuing {
            return None;
        }
    }
    let candidates = candidates_for(ed, &ctx, manual);
    if candidates.is_empty() {
        return None;
    }
    let selected_idx = previous_selected
        .and_then(|value| candidates.iter().position(|c| c.value == value))
        .unwrap_or(0);
    Some(CompletionPopup {
        buffer_id,
        start: ctx.start,
        end: point,
        path_like: ctx.path_like,
        candidates,
        selected_idx,
    })
}

/// Manual `completion-at-point` command.
pub fn completion_at_point(ed: &mut Editor) {
    if !can_complete(ed) {
        ed.completion = None;
        ed.message("No completion at point");
        return;
    }
    match build_popup(ed, true, None) {
        Some(popup) => ed.completion = Some(popup),
        None => {
            ed.completion = None;
            ed.message("No completion at point");
        }
    }
}

/// Accept the selected candidate, replacing the prefix in one undo group.
pub fn accept_completion(ed: &mut Editor) {
    let Some(popup) = ed.completion.take() else {
        return;
    };
    if ed.active_buffer_id() != popup.buffer_id || ed.active_buffer().read_only {
        return;
    }
    let Some(candidate) = popup.selected().cloned() else {
        return;
    };
    let value = candidate.value;
    let buf = ed.active_buffer_mut();
    let len = buf.text.len_chars();
    let start = popup.start.min(len);
    let end = popup.end.min(len);
    if start > end {
        return;
    }
    buf.undo.break_undo_chain();
    buf.undo.push_boundary();
    if start < end {
        buf.delete(start, end);
    }
    buf.insert(start, &value, false);
    buf.point = (start + value.chars().count()).min(buf.text.len_chars());
    buf.deactivate_mark();
    ed.ensure_active_visible();
    ed.last_command = Some(CommandId::CompletionAtPoint);
    if value.ends_with('/')
        && let Some(next) = build_popup(ed, false, None)
    {
        ed.completion = Some(next);
    }
}

/// Intercept only the popup's five keys while it is open.
pub fn handle_popup_key(ed: &mut Editor, key: KeyStroke) -> bool {
    if ed.completion.is_none()
        || ed.minibuffer.is_some()
        || ed.isearch.is_some()
        || ed.query_replace.is_some()
        || !ed.pending_keys.is_empty()
        || ed.prefix_arg.is_some()
        || ed.prefix_building
    {
        return false;
    }

    if key == KeyStroke::ctrl('n')
        || (key.code == Key::Tab && !key.ctrl && !key.meta && !key.shift)
    {
        if let Some(popup) = ed.completion.as_mut() {
            popup.select_next();
        }
        return true;
    }
    if key == KeyStroke::ctrl('p') {
        if let Some(popup) = ed.completion.as_mut() {
            popup.select_prev();
        }
        return true;
    }
    if key == KeyStroke::ctrl('g') {
        ed.completion = None;
        return true;
    }
    if key.code == Key::Enter && !key.ctrl && !key.meta && !key.shift {
        accept_completion(ed);
        return true;
    }
    false
}

/// Refresh or close the popup after a normal key passed through it.
pub fn update_after_key(ed: &mut Editor, raw_key: KeyStroke, popup_was_active: bool) {
    if ed.minibuffer.is_some() || ed.isearch.is_some() || ed.query_replace.is_some() {
        ed.completion = None;
        return;
    }
    if !can_complete(ed) {
        ed.completion = None;
        return;
    }
    let active_id = ed.active_buffer_id();
    if let Some(popup) = ed.completion.as_ref()
        && popup.buffer_id != active_id
    {
        ed.completion = None;
        return;
    }

    let key_can_edit = match raw_key.code {
        Key::Char(c) if !raw_key.ctrl && !raw_key.meta => !c.is_control(),
        Key::Backspace if !raw_key.ctrl && !raw_key.meta => true,
        Key::Delete if !raw_key.ctrl && !raw_key.meta => true,
        Key::Char('d') if raw_key.ctrl && !raw_key.meta => true,
        _ => false,
    };
    let auto_edit = key_can_edit
        && matches!(
            ed.last_command,
            Some(CommandId::SelfInsert | CommandId::BackwardDeleteChar | CommandId::DeleteChar)
        );
    if !popup_was_active && !auto_edit {
        return;
    }

    let previous_selected = ed
        .completion
        .as_ref()
        .and_then(|p| p.selected().map(|c| c.value.clone()));
    let manual = false;
    match build_popup(ed, manual, previous_selected) {
        Some(popup) => ed.completion = Some(popup),
        None => ed.completion = None,
    }
}
