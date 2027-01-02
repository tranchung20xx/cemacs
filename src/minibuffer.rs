use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::buffer::undo::{PreEditState, UndoEdit, UndoLog};
use crate::buffer::TextBuffer;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MinibufferMode {
    FindFile,
    FindFileAtPoint,
    WriteFile,
    InsertFile,
    SwitchBuffer,
    KillBuffer,
    ExecuteExtended,
    GotoLine,
    DescribeCommand,
    SelectTheme,
    YesNoQuit,
    YesNoKillBuffer,
    QueryReplaceSearch,
    QueryReplaceWith,
    DiredDir,
    DiredCreateDir,
    DiredRename,
    DiredCopy,
    DiredChmod,
    DiredDeleteConfirm,
    CompileCommand,
    GrepFind,
    FdFind,
    CommentPrefix,
    InsertSnippet,
    ShellCommand,
    AsyncShellCommand,
    VisitTagsTable,
    FindTag,
    SelectTag,
    YankHistory,
}

impl MinibufferMode {
    pub const ALL: &'static [MinibufferMode] = &[
        MinibufferMode::FindFile,
        MinibufferMode::FindFileAtPoint,
        MinibufferMode::WriteFile,
        MinibufferMode::InsertFile,
        MinibufferMode::SwitchBuffer,
        MinibufferMode::KillBuffer,
        MinibufferMode::ExecuteExtended,
        MinibufferMode::GotoLine,
        MinibufferMode::DescribeCommand,
        MinibufferMode::SelectTheme,
        MinibufferMode::YesNoQuit,
        MinibufferMode::YesNoKillBuffer,
        MinibufferMode::QueryReplaceSearch,
        MinibufferMode::QueryReplaceWith,
        MinibufferMode::DiredDir,
        MinibufferMode::DiredCreateDir,
        MinibufferMode::DiredRename,
        MinibufferMode::DiredCopy,
        MinibufferMode::DiredChmod,
        MinibufferMode::DiredDeleteConfirm,
        MinibufferMode::CompileCommand,
        MinibufferMode::GrepFind,
        MinibufferMode::FdFind,
        MinibufferMode::CommentPrefix,
        MinibufferMode::InsertSnippet,
        MinibufferMode::ShellCommand,
        MinibufferMode::AsyncShellCommand,
        MinibufferMode::VisitTagsTable,
        MinibufferMode::FindTag,
        MinibufferMode::SelectTag,
        MinibufferMode::YankHistory,
    ];

    /// Stable identifier used when persisting minibuffer history.
    pub fn name(self) -> &'static str {
        match self {
            MinibufferMode::FindFile => "find-file",
            MinibufferMode::FindFileAtPoint => "find-file-at-point",
            MinibufferMode::WriteFile => "write-file",
            MinibufferMode::InsertFile => "insert-file",
            MinibufferMode::SwitchBuffer => "switch-buffer",
            MinibufferMode::KillBuffer => "kill-buffer",
            MinibufferMode::ExecuteExtended => "execute-extended",
            MinibufferMode::GotoLine => "goto-line",
            MinibufferMode::DescribeCommand => "describe-command",
            MinibufferMode::SelectTheme => "select-theme",
            MinibufferMode::YesNoQuit => "yes-no-quit",
            MinibufferMode::YesNoKillBuffer => "yes-no-kill-buffer",
            MinibufferMode::QueryReplaceSearch => "query-replace-search",
            MinibufferMode::QueryReplaceWith => "query-replace-with",
            MinibufferMode::DiredDir => "dired-dir",
            MinibufferMode::DiredCreateDir => "dired-create-dir",
            MinibufferMode::DiredRename => "dired-rename",
            MinibufferMode::DiredCopy => "dired-copy",
            MinibufferMode::DiredChmod => "dired-chmod",
            MinibufferMode::DiredDeleteConfirm => "dired-delete-confirm",
            MinibufferMode::CompileCommand => "compile-command",
            MinibufferMode::GrepFind => "grep-find",
            MinibufferMode::FdFind => "fd-find",
            MinibufferMode::CommentPrefix => "comment-prefix",
            MinibufferMode::InsertSnippet => "insert-snippet",
            MinibufferMode::ShellCommand => "shell-command",
            MinibufferMode::AsyncShellCommand => "async-shell-command",
            MinibufferMode::VisitTagsTable => "visit-tags-table",
            MinibufferMode::FindTag => "find-tag",
            MinibufferMode::SelectTag => "select-tag",
            MinibufferMode::YankHistory => "yank-history",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|m| m.name() == name)
    }

    pub fn is_path_mode(self) -> bool {
        matches!(
            self,
            MinibufferMode::FindFile
                | MinibufferMode::FindFileAtPoint
                | MinibufferMode::WriteFile
                | MinibufferMode::InsertFile
                | MinibufferMode::DiredDir
                | MinibufferMode::DiredCreateDir
                | MinibufferMode::DiredRename
                | MinibufferMode::DiredCopy
                | MinibufferMode::VisitTagsTable
        )
    }

    /// Whether path completion should offer a "." candidate selecting the
    /// currently listed directory (find-file and dired directory prompts).
    pub fn includes_current_dir_candidate(self) -> bool {
        matches!(
            self,
            MinibufferMode::FindFile
                | MinibufferMode::FindFileAtPoint
                | MinibufferMode::VisitTagsTable
                | MinibufferMode::DiredDir
                | MinibufferMode::DiredRename
                | MinibufferMode::DiredCopy
        )
    }

    pub fn drills_dir_on_ret(self) -> bool {
        matches!(
            self,
            MinibufferMode::FindFile
                | MinibufferMode::FindFileAtPoint
                | MinibufferMode::WriteFile
                | MinibufferMode::InsertFile
                | MinibufferMode::VisitTagsTable
                | MinibufferMode::DiredCreateDir
                | MinibufferMode::DiredRename
                | MinibufferMode::DiredCopy
        )
    }

    pub fn supports_inline_file_completion(self) -> bool {
        matches!(
            self,
            MinibufferMode::ShellCommand
                | MinibufferMode::AsyncShellCommand
                | MinibufferMode::CompileCommand
                | MinibufferMode::GrepFind
        )
    }

    pub fn is_history_only(self) -> bool {
        matches!(
            self,
            MinibufferMode::GotoLine
                | MinibufferMode::DiredChmod
                | MinibufferMode::QueryReplaceSearch
                | MinibufferMode::QueryReplaceWith
                | MinibufferMode::CompileCommand
                | MinibufferMode::GrepFind
                | MinibufferMode::CommentPrefix
                | MinibufferMode::ShellCommand
                | MinibufferMode::AsyncShellCommand
                | MinibufferMode::FindTag
        )
    }

    /// Whether the bottom row should render inline fido completion candidates.
    /// Shell, query-replace, confirmation, and find-tag prompts only navigate
    /// history with `M-n`/`M-p`.
    pub fn shows_inline_completions(self) -> bool {
        !matches!(
            self,
            MinibufferMode::QueryReplaceSearch
                | MinibufferMode::QueryReplaceWith
                | MinibufferMode::CompileCommand
                | MinibufferMode::GrepFind
                | MinibufferMode::ShellCommand
                | MinibufferMode::AsyncShellCommand
                | MinibufferMode::YesNoQuit
                | MinibufferMode::YesNoKillBuffer
                | MinibufferMode::DiredDeleteConfirm
                | MinibufferMode::FindTag
        )
    }

    pub fn accepts_match_on_ret(self) -> bool {
        matches!(
            self,
            MinibufferMode::FindFile
                | MinibufferMode::FindFileAtPoint
                | MinibufferMode::DiredDir
                | MinibufferMode::WriteFile
                | MinibufferMode::InsertFile
                | MinibufferMode::DiredCreateDir
                | MinibufferMode::DiredRename
                | MinibufferMode::DiredCopy
                | MinibufferMode::SwitchBuffer
                | MinibufferMode::KillBuffer
                | MinibufferMode::ExecuteExtended
                | MinibufferMode::DescribeCommand
                | MinibufferMode::SelectTheme
                | MinibufferMode::CommentPrefix
                | MinibufferMode::InsertSnippet
                | MinibufferMode::FdFind
                | MinibufferMode::VisitTagsTable
                | MinibufferMode::SelectTag
                | MinibufferMode::YankHistory
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionCandidate {
    pub display: String,
    pub value: String,
}

impl CompletionCandidate {
    pub fn same(s: impl Into<String>) -> Self {
        let s = s.into();
        Self {
            display: s.clone(),
            value: s,
        }
    }
}

/// Cycle `idx` through `0..len`, returning `idx` unchanged when empty.
pub(crate) fn rotated_index(idx: usize, len: usize, forward: bool) -> usize {
    if len == 0 {
        idx
    } else if forward {
        (idx + 1) % len
    } else if idx == 0 {
        len - 1
    } else {
        idx - 1
    }
}

#[derive(Debug, Clone)]
pub struct Minibuffer {
    pub mode: MinibufferMode,
    pub prompt: String,
    pub input: TextBuffer,
    pub point: usize,
    pub mark: Option<usize>,
    pub mark_active: bool,
    pub undo: UndoLog,
    state_id: u64,
    pub history_idx: Option<usize>,
    pub saved_input: String,
    pub candidates: Vec<CompletionCandidate>,
    /// Precomputed candidate source for pickers that do not recompute the
    /// listing on every keystroke (e.g. fd-find).
    pub source_candidates: Vec<CompletionCandidate>,
    pub selected_idx: usize,
    pub extra: Option<String>,
    /// Focused buffer's directory; relative paths resolve against this.
    pub base_dir: PathBuf,
}

impl Minibuffer {
    pub fn new(mode: MinibufferMode, prompt: impl Into<String>, initial: &str) -> Self {
        let input = TextBuffer::from(initial);
        let point = input.len_chars();
        Self {
            mode,
            prompt: prompt.into(),
            input,
            point,
            mark: None,
            mark_active: false,
            undo: UndoLog::new(),
            state_id: 0,
            history_idx: None,
            saved_input: String::new(),
            candidates: Vec::new(),
            source_candidates: Vec::new(),
            selected_idx: 0,
            extra: None,
            base_dir: PathBuf::from("."),
        }
    }

    fn pre_edit(&self) -> PreEditState {
        PreEditState {
            point: self.point,
            mark: self.mark,
            mark_active: self.mark_active,
            state: self.state_id,
        }
    }

    fn bump_state(&mut self) -> u64 {
        self.state_id = self.state_id.wrapping_add(1);
        self.state_id
    }

    fn shift_mark_on_insert(mark: &mut Option<usize>, pos: usize, len: usize) {
        if let Some(m) = mark.as_mut()
            && *m >= pos
        {
            *m += len;
        }
    }

    fn shift_mark_on_delete(mark: &mut Option<usize>, pos: usize, end: usize) {
        if let Some(m) = mark.as_mut() {
            if *m >= end {
                *m -= end - pos;
            } else if *m > pos {
                *m = pos;
            }
        }
    }

    pub fn set_mark(&mut self, pos: usize) {
        self.mark = Some(pos.min(self.input.len_chars()));
        self.mark_active = true;
    }

    pub fn deactivate_mark(&mut self) {
        self.mark_active = false;
    }

    pub fn active_region(&self) -> Option<(usize, usize)> {
        if !self.mark_active {
            return None;
        }
        let m = self.mark?.min(self.input.len_chars());
        let p = self.point.min(self.input.len_chars());
        Some(if p <= m { (p, m) } else { (m, p) })
    }

    pub fn kill_region(&mut self) -> Option<String> {
        let (lo, hi) = self.active_region()?;
        if lo == hi {
            self.deactivate_mark();
            return Some(String::new());
        }
        let text = self.delete_range(lo, hi);
        self.point = lo;
        self.deactivate_mark();
        Some(text)
    }

    pub fn copy_region(&mut self) -> Option<String> {
        let (lo, hi) = self.active_region()?;
        let text = self.input.slice(lo, hi);
        self.deactivate_mark();
        Some(text)
    }

    pub fn delete_range(&mut self, start: usize, end: usize) -> String {
        let len = self.input.len_chars();
        let lo = start.min(len);
        let hi = end.min(len).max(lo);
        if lo == hi {
            return String::new();
        }
        let pre = self.pre_edit();
        let removed = self.input.delete(lo, hi);
        let new_state = self.bump_state();
        self.undo.push_boundary();
        self.undo.record_delete(lo, &removed, pre, new_state);
        Self::shift_mark_on_delete(&mut self.mark, lo, hi);
        removed
    }

    pub fn undo(&mut self) -> bool {
        let mut mark = self.mark;
        let Some((pt, restored_mark, mark_active, state)) = self.undo.undo(
            &mut self.input,
            self.point,
            self.mark,
            self.mark_active,
            &mut |edit| match edit {
                UndoEdit::Insert { pos, len } => Self::shift_mark_on_insert(&mut mark, pos, len),
                UndoEdit::Delete { pos, len } => {
                    Self::shift_mark_on_delete(&mut mark, pos, pos + len)
                }
            },
        ) else {
            return false;
        };
        let len = self.input.len_chars();
        self.point = pt.min(len);
        self.mark = restored_mark.map(|m| m.min(len));
        self.mark_active = mark_active;
        self.state_id = state;
        true
    }

    pub fn redo(&mut self) -> bool {
        let mut mark = self.mark;
        let Some((pt, restored_mark, mark_active, state)) = self.undo.redo(
            &mut self.input,
            self.point,
            self.mark,
            self.mark_active,
            &mut |edit| match edit {
                UndoEdit::Insert { pos, len } => Self::shift_mark_on_insert(&mut mark, pos, len),
                UndoEdit::Delete { pos, len } => {
                    Self::shift_mark_on_delete(&mut mark, pos, pos + len)
                }
            },
        ) else {
            return false;
        };
        let len = self.input.len_chars();
        self.point = pt.min(len);
        self.mark = restored_mark.map(|m| m.min(len));
        self.mark_active = mark_active;
        self.state_id = state;
        true
    }

    pub fn value(&self) -> String {
        self.input.to_string()
    }

    pub fn set_value(&mut self, val: &str) {
        let old_len = self.input.len_chars();
        let pre = self.pre_edit();
        let old = if old_len > 0 {
            self.input.delete(0, old_len)
        } else {
            String::new()
        };
        self.undo.push_boundary();
        if !old.is_empty() {
            let st = self.bump_state();
            self.undo.record_delete(0, &old, pre, st);
        }
        if !val.is_empty() {
            let pre_ins = PreEditState {
                point: 0,
                mark: None,
                mark_active: false,
                state: self.state_id,
            };
            self.input.insert(0, val);
            let st = self.bump_state();
            self.undo.record_insert(0, val, pre_ins, st, false);
        }
        self.point = self.input.len_chars();
        self.mark = None;
        self.mark_active = false;
    }

    pub fn set_candidates(&mut self, cands: Vec<CompletionCandidate>) {
        self.candidates = cands;
        self.selected_idx = 0;
    }

    pub fn selected(&self) -> Option<&CompletionCandidate> {
        self.candidates.get(self.selected_idx)
    }

    pub fn rotate_next(&mut self) {
        self.selected_idx = rotated_index(self.selected_idx, self.candidates.len(), true);
    }

    pub fn rotate_prev(&mut self) {
        self.selected_idx = rotated_index(self.selected_idx, self.candidates.len(), false);
    }

    pub fn insert_str(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let pre = self.pre_edit();
        let pos = self.point;
        let len = s.chars().count();
        self.input.insert(pos, s);
        let new_state = self.bump_state();
        self.undo.record_insert(pos, s, pre, new_state, len == 1);
        Self::shift_mark_on_insert(&mut self.mark, pos, len);
        self.point += len;
    }

    pub fn replace_range(&mut self, start: usize, end: usize, replacement: &str) {
        let len = self.input.len_chars();
        let lo = start.min(len);
        let hi = end.min(len).max(lo);
        self.undo.push_boundary();
        if hi > lo {
            let pre = self.pre_edit();
            let removed = self.input.delete(lo, hi);
            let st = self.bump_state();
            self.undo.record_delete(lo, &removed, pre, st);
            Self::shift_mark_on_delete(&mut self.mark, lo, hi);
        }
        if !replacement.is_empty() {
            let pre = self.pre_edit();
            let rlen = replacement.chars().count();
            self.input.insert(lo, replacement);
            let st = self.bump_state();
            self.undo.record_insert(lo, replacement, pre, st, false);
            Self::shift_mark_on_insert(&mut self.mark, lo, rlen);
            self.point = lo + rlen;
        } else {
            self.point = lo;
        }
    }

    pub fn delete_backward(&mut self) {
        if self.point > 0 {
            let prev = self.point - 1;
            self.delete_range(prev, self.point);
            self.point = prev;
        }
    }

    pub fn delete_forward(&mut self) {
        if self.point < self.input.len_chars() {
            self.delete_range(self.point, self.point + 1);
        }
    }

    pub fn kill_to_end(&mut self) -> String {
        let len = self.input.len_chars();
        if self.point < len {
            self.delete_range(self.point, len)
        } else {
            String::new()
        }
    }

    pub fn backward_char(&mut self) {
        self.point = self.point.saturating_sub(1);
    }

    pub fn forward_char(&mut self) {
        self.point = (self.point + 1).min(self.input.len_chars());
    }

    pub fn forward_word(&mut self) {
        self.point = crate::buffer::word_end(&self.input, self.point);
    }

    pub fn backward_word(&mut self) {
        self.point = crate::buffer::word_start(&self.input, self.point);
    }

    pub fn kill_word(&mut self) -> String {
        let start = self.point;
        let end = crate::buffer::word_end(&self.input, start);
        if end > start {
            let killed = self.delete_range(start, end);
            self.point = start;
            killed
        } else {
            String::new()
        }
    }

    pub fn beginning_of_line(&mut self) {
        self.point = 0;
    }

    pub fn end_of_line(&mut self) {
        self.point = self.input.len_chars();
    }

    /// True when Backspace should delete an entire path segment instead of one char.
    pub fn should_backspace_updir(&self) -> bool {
        if !self.mode.is_path_mode() || self.point != self.input.len_chars() || self.point == 0 {
            return false;
        }
        let val = self.value();
        if val.ends_with('/') {
            return true;
        }
        let base = val.rsplit('/').next().unwrap_or(&val);
        if self.candidates.iter().any(|c| c.display == base) {
            return true;
        }
        resolve_against(&self.base_dir, &val).exists()
    }

    /// Emacs `icomplete-fido-backward-updir`: delete back to the previous `/`.
    /// Returns `true` if a path segment was removed.
    pub fn backward_updir(&mut self) -> bool {
        if self.point == 0 {
            return false;
        }
        let val = self.value();
        let before: String = val.chars().take(self.point).collect();
        let trimmed = before.strip_suffix('/').unwrap_or(&before);
        if let Some(slash) = trimmed.rfind('/') {
            let new_end = trimmed[..slash + 1].chars().count();
            self.delete_range(new_end, self.point);
            self.point = new_end;
            true
        } else {
            false
        }
    }

    pub fn backward_kill_word(&mut self) -> String {
        let end = self.point;
        let start = crate::buffer::word_start(&self.input, end);
        if start < end {
            let killed = self.delete_range(start, end);
            self.point = start;
            killed
        } else {
            String::new()
        }
    }

    pub fn history_prev(&mut self, history: &History) {
        let list = history.get(self.mode);
        if list.is_empty() {
            return;
        }
        let next_idx = match self.history_idx {
            None => {
                self.saved_input = self.value();
                list.len() - 1
            }
            Some(0) => 0,
            Some(i) => i - 1,
        };
        self.history_idx = Some(next_idx);
        self.set_value(&list[next_idx]);
    }

    pub fn history_next(&mut self, history: &History) {
        let list = history.get(self.mode);
        let Some(cur) = self.history_idx else {
            return;
        };
        if cur + 1 >= list.len() {
            self.history_idx = None;
            let saved = self.saved_input.clone();
            self.set_value(&saved);
        } else {
            let next_idx = cur + 1;
            self.history_idx = Some(next_idx);
            self.set_value(&list[next_idx]);
        }
    }
}

#[derive(Debug, Default, Clone)]
pub struct History {
    map: HashMap<MinibufferMode, Vec<String>>,
}

impl History {
    pub fn push(&mut self, mode: MinibufferMode, item: String) {
        if item.is_empty() {
            return;
        }
        let list = self.map.entry(mode).or_default();
        if list.last().map(String::as_str) != Some(item.as_str()) {
            list.push(item);
            if list.len() > 100 {
                list.remove(0);
            }
        }
    }

    pub fn get(&self, mode: MinibufferMode) -> &[String] {
        self.map.get(&mode).map(Vec::as_slice).unwrap_or(&[])
    }

    /// Persist all mode histories as `mode<TAB>escaped_value` lines.
    pub fn save_to(&self, path: &Path) -> io::Result<()> {
        let mut out = String::new();
        for &mode in MinibufferMode::ALL {
            let Some(list) = self.map.get(&mode) else {
                continue;
            };
            let name = mode.name();
            for item in list {
                out.push_str(name);
                out.push('\t');
                out.push_str(&escape_history_value(item));
                out.push('\n');
            }
        }
        crate::fsutil::atomic_write(path, out.as_bytes())
    }

    /// Load persisted history. A missing file yields an empty history.
    pub fn load_from(path: &Path) -> io::Result<History> {
        let content = match fs::read_to_string(path) {
            Ok(c) => c,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(History::default()),
            Err(e) => return Err(e),
        };
        let mut history = History::default();
        for line in content.lines() {
            let Some((mode_str, raw_val)) = line.split_once('\t') else {
                continue;
            };
            let Some(mode) = MinibufferMode::from_name(mode_str) else {
                continue;
            };
            let val = unescape_history_value(raw_val);
            if !val.is_empty() {
                history.push(mode, val);
            }
        }
        Ok(history)
    }
}

fn escape_history_value(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for c in v.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
    out
}

fn unescape_history_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('t') => out.push('\t'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Resolve the history file location from environment values.
pub fn history_file_path_from(
    xdg_config_home: Option<&OsStr>,
    home: Option<&OsStr>,
    appdata: Option<&OsStr>,
) -> Option<PathBuf> {
    crate::config::config_dir_from(xdg_config_home, home, appdata)
        .map(|d| d.join("history"))
}

pub fn history_file_path() -> Option<PathBuf> {
    crate::config::history_file_path()
}

/// Score `query` against `candidate` using Emacs-style `flex` matching.
/// Higher is better; returns `None` when `query` is not a subsequence.
/// Uses an optimal alignment (dynamic programming) over query and candidate
/// characters, rewarding consecutive matches and word-boundary starts while
/// penalizing skipped characters.
pub fn flex_score(query: &str, candidate: &str) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    let mut prev = Vec::new();
    let mut cur = Vec::new();
    if query.is_ascii() && candidate.is_ascii() {
        let q = query.to_ascii_lowercase().into_bytes();
        flex_score_tokens(&q, candidate.as_bytes(), candidate.len(), &mut prev, &mut cur)
    } else {
        let q = lower_chars(query);
        let c = lower_chars(candidate);
        flex_score_tokens(&q, &c, candidate.chars().count(), &mut prev, &mut cur)
    }
}

fn lower_chars(s: &str) -> Vec<char> {
    s.chars().flat_map(|c| c.to_lowercase()).collect()
}

const FLEX_BASE: i32 = 10;
const FLEX_START_BONUS: i32 = 25;
const FLEX_BOUNDARY_BONUS: i32 = 18;
const FLEX_CONSECUTIVE_BONUS: i32 = 20;
const FLEX_GAP_PENALTY: i32 = 3;
const FLEX_NEG: i32 = i32::MIN / 4;

fn flex_is_boundary(ch: char) -> bool {
    matches!(ch, '-' | '_' | '/' | '.' | ' ')
}

#[inline]
fn flex_match_bonus(j: usize, boundary_prev: bool) -> i32 {
    let mut bonus = FLEX_BASE;
    if j == 0 {
        bonus += FLEX_START_BONUS;
    } else if boundary_prev {
        bonus += FLEX_BOUNDARY_BONUS;
    }
    bonus
}

trait FlexToken: Copy + PartialEq {
    /// Lowercase a raw token; inputs that are already lowercased return self.
    fn lowered(self) -> Self;
    fn boundary(self) -> bool;
}

impl FlexToken for u8 {
    fn lowered(self) -> Self {
        self.to_ascii_lowercase()
    }
    fn boundary(self) -> bool {
        flex_is_boundary(self as char)
    }
}

impl FlexToken for char {
    fn lowered(self) -> Self {
        self
    }
    fn boundary(self) -> bool {
        flex_is_boundary(self)
    }
}

/// Shared DP scorer. `q` is already lowercased; tokens compare via
/// `lowered()` so the ASCII byte path avoids allocating lowercased strings.
/// Reuses `prev` and `cur` scratch buffers across candidates.
fn flex_score_tokens<T: FlexToken>(
    q: &[T],
    candidate: &[T],
    score_len: usize,
    prev: &mut Vec<i32>,
    cur: &mut Vec<i32>,
) -> Option<i32> {
    let m = candidate.len();
    if q.len() > m {
        return None;
    }
    // Cheap ordered-subsequence prefilter before running the DP.
    let mut qi = 0usize;
    for token in candidate {
        if qi < q.len() && token.lowered() == q[qi] {
            qi += 1;
        }
    }
    if qi != q.len() {
        return None;
    }

    prev.clear();
    prev.resize(m, FLEX_NEG);
    for j in 0..m {
        if candidate[j].lowered() == q[0] {
            let boundary = j > 0 && candidate[j - 1].boundary();
            prev[j] = flex_match_bonus(j, boundary) - FLEX_GAP_PENALTY * j as i32;
        }
    }

    cur.clear();
    cur.resize(m, FLEX_NEG);
    for &qc in q.iter().skip(1) {
        cur.fill(FLEX_NEG);
        let mut best_prev = FLEX_NEG;
        for j in 0..m {
            if j > 0 {
                let k = j - 1;
                if prev[k] != FLEX_NEG {
                    let candidate_score = prev[k] + FLEX_GAP_PENALTY * k as i32;
                    if candidate_score > best_prev {
                        best_prev = candidate_score;
                    }
                }
            }
            if candidate[j].lowered() != qc {
                continue;
            }
            let mut best = FLEX_NEG;
            if best_prev != FLEX_NEG {
                best = best_prev - FLEX_GAP_PENALTY * (j - 1) as i32;
            }
            if j > 0 && prev[j - 1] != FLEX_NEG {
                let adjacent = prev[j - 1] + FLEX_CONSECUTIVE_BONUS;
                if adjacent > best {
                    best = adjacent;
                }
            }
            if best != FLEX_NEG {
                let boundary = j > 0 && candidate[j - 1].boundary();
                cur[j] = best + flex_match_bonus(j, boundary);
            }
        }
        std::mem::swap(prev, cur);
    }

    let best = prev.iter().copied().max().filter(|&s| s != FLEX_NEG)?;
    Some(best - score_len as i32)
}

pub fn flex_filter(query: &str, items: Vec<CompletionCandidate>) -> Vec<CompletionCandidate> {
    if query.is_empty() {
        return items;
    }
    let ascii_query = query.is_ascii().then(|| query.to_ascii_lowercase().into_bytes());
    let mut lower_query: Option<Vec<char>> = None;
    let mut prev = Vec::new();
    let mut cur = Vec::new();
    let mut scored: Vec<(i32, usize, CompletionCandidate)> = items
        .into_iter()
        .enumerate()
        .filter_map(|(idx, cand)| {
            let score = if let Some(q) = ascii_query.as_deref() {
                if cand.display.is_ascii() {
                    flex_score_tokens(q, cand.display.as_bytes(), cand.display.len(), &mut prev, &mut cur)
                } else {
                    let lq = lower_query.get_or_insert_with(|| lower_chars(query));
                    let c = lower_chars(&cand.display);
                    let n = cand.display.chars().count();
                    flex_score_tokens(lq.as_slice(), &c, n, &mut prev, &mut cur)
                }
            } else {
                let lq = lower_query.get_or_insert_with(|| lower_chars(query));
                let c = lower_chars(&cand.display);
                let n = cand.display.chars().count();
                flex_score_tokens(lq.as_slice(), &c, n, &mut prev, &mut cur)
            };
            score.map(|s| (s, idx, cand))
        })
        .collect();
    scored.sort_unstable_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let mut out = Vec::with_capacity(scored.len());
    out.extend(scored.into_iter().map(|(_, _, c)| c));
    out
}

pub fn complete_path_fido(
    input: &str,
    base_dir: &Path,
    include_current: bool,
    show_hidden: bool,
) -> Vec<CompletionCandidate> {
    let expanded = if input == "~" {
        let home = expand_tilde("~");
        format!("{}/", home.trim_end_matches('/'))
    } else {
        expand_tilde(input)
    };
    let (dir, query) = if expanded.is_empty() {
        (PathBuf::from("."), String::new())
    } else if expanded.ends_with('/') {
        (PathBuf::from(&expanded), String::new())
    } else {
        let p = PathBuf::from(&expanded);
        match p.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => (
                parent.to_path_buf(),
                p.file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string(),
            ),
            _ => (PathBuf::from("."), expanded.clone()),
        }
    };

    let read_dir = if dir.is_absolute() {
        dir.clone()
    } else {
        base_dir.join(&dir)
    };
    let Ok(entries) = std::fs::read_dir(&read_dir) else {
        return Vec::new();
    };

    let tilde_prefix = if input == "~" {
        Some("~/".to_string())
    } else if input.starts_with("~/") {
        if input.ends_with('/') {
            Some(input.to_string())
        } else {
            input
                .rfind('/')
                .map(|slash| input[..=slash].to_string())
        }
    } else {
        None
    };
    let bare_names = dir == Path::new(".") && !expanded.starts_with("./");
    let value_prefix = if let Some(prefix) = tilde_prefix {
        prefix
    } else if bare_names {
        String::new()
    } else {
        let base = dir.to_string_lossy();
        if base.ends_with('/') {
            base.into_owned()
        } else {
            format!("{base}/")
        }
    };
    let make_value = |display: &str| {
        if bare_names {
            display.to_string()
        } else {
            let mut value = String::with_capacity(value_prefix.len() + display.len());
            value.push_str(&value_prefix);
            value.push_str(display);
            value
        }
    };

    let mut items = Vec::new();
    if include_current {
        // "." selects the directory being listed. Its value has no trailing
        // slash so RET submits it (opening the directory in dired) rather
        // than drilling into it.
        items.push(CompletionCandidate {
            display: ".".to_string(),
            value: make_value("."),
        });
    }
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if !show_hidden && name.starts_with('.') {
            continue;
        }
        // Follow symlinks so a link to a directory is offered with a trailing
        // slash and can be descended into. Avoid an extra stat for ordinary
        // entries by using the directory entry's file type first.
        let is_dir = match entry.file_type() {
            Ok(ft) if ft.is_symlink() => std::fs::metadata(entry.path())
                .map(|m| m.is_dir())
                .unwrap_or(false),
            Ok(ft) => ft.is_dir(),
            Err(_) => std::fs::metadata(entry.path())
                .map(|m| m.is_dir())
                .unwrap_or(false),
        };
        let mut display = name;
        if is_dir {
            display.push('/');
        }
        let value = make_value(&display);
        items.push(CompletionCandidate { display, value });
    }
    items.sort_by(|a, b| cmp_path_display(&a.display, &b.display));
    flex_filter(&query, items)
}

fn cmp_path_display(a: &str, b: &str) -> std::cmp::Ordering {
    if a.is_ascii() && b.is_ascii() {
        let mut ai = a.bytes().map(|b| b.to_ascii_lowercase());
        let mut bi = b.bytes().map(|b| b.to_ascii_lowercase());
        loop {
            match (ai.next(), bi.next()) {
                (Some(x), Some(y)) => {
                    let ord = x.cmp(&y);
                    if ord != std::cmp::Ordering::Equal {
                        return ord;
                    }
                }
                (None, None) => return std::cmp::Ordering::Equal,
                (None, Some(_)) => return std::cmp::Ordering::Less,
                (Some(_), None) => return std::cmp::Ordering::Greater,
            }
        }
    } else {
        a.to_lowercase().cmp(&b.to_lowercase())
    }
}

/// Expand `~` and resolve a possibly-relative path against `base_dir`.
pub fn resolve_against(base_dir: &Path, input: &str) -> PathBuf {
    let expanded = expand_tilde(input);
    let p = Path::new(&expanded);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        base_dir.join(p)
    }
}

pub fn expand_tilde(path: &str) -> String {
    if (path == "~" || path.starts_with("~/"))
        && let Ok(home) = std::env::var("HOME")
    {
        return format!("{home}{}", &path[1..]);
    }
    path.to_string()
}