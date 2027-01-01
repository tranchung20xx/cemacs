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
    let before = buf.text.slice(line_start, point);
    let before_len = before.chars().count();
    let path_len = before
        .chars()
        .rev()
        .take_while(|&ch| is_path_token_char(ch))
        .count();
    let path_start = before_len - path_len;
    if path_len > 0 {
        let path_token: String = before.chars().skip(path_start).collect();
        if is_path_like(&path_token) {
            return Some(CompletionContext {
                start: line_start + path_start,
                prefix: path_token,
                path_like: true,
            });
        }
    }

    let word_len = before
        .chars()
        .rev()
        .take_while(|&ch| is_word_char(ch))
        .count();
    if word_len == 0 {
        return None;
    }
    let word_start = before_len - word_len;
    let prefix: String = before.chars().skip(word_start).collect();
    Some(CompletionContext {
        start: line_start + word_start,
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
        let (slice, base_offset): (String, usize) = if manual {
            let len = buf.text.len_chars();
            let end = remaining.min(len);
            (buf.text.slice(0, end), 0)
        } else {
            // Automatic completion only needs a bounded window around point
            // in the current buffer, not a full-buffer copy.
            let len = buf.text.len_chars();
            let center = active_point.min(len);
            let start = center.saturating_sub(remaining / 2);
            let end = (center.saturating_add(remaining / 2)).min(len);
            (buf.text.slice(start, end), start)
        };
        let active_rel = active_point.saturating_sub(base_offset);
        let mut word_start: Option<usize> = None;
        let mut consider = |word: &str, start: usize, end: usize| -> bool {
            if word.is_empty() {
                return false;
            }
            if is_active && start <= active_rel && active_rel <= end {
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
        let mut word_start_byte: Option<(usize, usize)> = None;
        let mut char_idx = 0usize;
        for (byte_idx, ch) in slice.char_indices() {
            if is_word_char(ch) {
                if word_start.is_none() {
                    word_start = Some(char_idx);
                    word_start_byte = Some((byte_idx, char_idx));
                }
            } else if let Some((wb, wc)) = word_start_byte.take() {
                let _ = word_start.take();
                if consider(&slice[wb..byte_idx], wc, char_idx) {
                    break 'buffers;
                }
            }
            char_idx += 1;
        }
        if let Some((wb, wc)) = word_start_byte {
            let _ = word_start.take();
            if consider(&slice[wb..], wc, char_idx) {
                break 'buffers;
            }
        }
        scanned += char_idx;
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
