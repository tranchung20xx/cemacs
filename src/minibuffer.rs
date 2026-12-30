use std::collections::HashMap;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::buffer::GapBuffer;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MinibufferMode {
    FindFile,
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
}

impl MinibufferMode {
    pub const ALL: &'static [MinibufferMode] = &[
        MinibufferMode::FindFile,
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
    ];

    /// Stable identifier used when persisting minibuffer history.
    pub fn name(self) -> &'static str {
        match self {
            MinibufferMode::FindFile => "find-file",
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
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|m| m.name() == name)
    }

    pub fn is_path_mode(self) -> bool {
        matches!(
            self,
            MinibufferMode::FindFile
                | MinibufferMode::WriteFile
                | MinibufferMode::InsertFile
                | MinibufferMode::DiredDir
                | MinibufferMode::DiredCreateDir
                | MinibufferMode::DiredRename
                | MinibufferMode::DiredCopy
        )
    }

    /// Whether path completion should offer a "." candidate selecting the
    /// currently listed directory (find-file and dired directory prompts).
    pub fn includes_current_dir_candidate(self) -> bool {
        matches!(
            self,
            MinibufferMode::FindFile
                | MinibufferMode::DiredDir
                | MinibufferMode::DiredRename
                | MinibufferMode::DiredCopy
        )
    }

    pub fn drills_dir_on_ret(self) -> bool {
        matches!(
            self,
            MinibufferMode::FindFile
                | MinibufferMode::WriteFile
                | MinibufferMode::InsertFile
                | MinibufferMode::DiredCreateDir
                | MinibufferMode::DiredRename
                | MinibufferMode::DiredCopy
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
        )
    }

    pub fn accepts_match_on_ret(self) -> bool {
        matches!(
            self,
            MinibufferMode::FindFile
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

#[derive(Debug, Clone)]
pub struct Minibuffer {
    pub mode: MinibufferMode,
    pub prompt: String,
    pub input: GapBuffer,
    pub point: usize,
    pub history_idx: Option<usize>,
    pub saved_input: String,
    pub candidates: Vec<CompletionCandidate>,
    pub selected_idx: usize,
    pub extra: Option<String>,
    /// Focused buffer's directory; relative paths resolve against this.
    pub base_dir: PathBuf,
}

impl Minibuffer {
    pub fn new(mode: MinibufferMode, prompt: impl Into<String>, initial: &str) -> Self {
        let input = GapBuffer::from_str(initial);
        let point = input.len();
        Self {
            mode,
            prompt: prompt.into(),
            input,
            point,
            history_idx: None,
            saved_input: String::new(),
            candidates: Vec::new(),
            selected_idx: 0,
            extra: None,
            base_dir: PathBuf::from("."),
        }
    }

    pub fn value(&self) -> String {
        self.input.to_string()
    }

    pub fn set_value(&mut self, val: &str) {
        self.input = GapBuffer::from_str(val);
        self.point = self.input.len();
    }

    pub fn set_candidates(&mut self, cands: Vec<CompletionCandidate>) {
        self.candidates = cands;
        self.selected_idx = 0;
    }

    pub fn selected(&self) -> Option<&CompletionCandidate> {
        self.candidates.get(self.selected_idx)
    }

    pub fn rotate_next(&mut self) {
        if !self.candidates.is_empty() {
            self.selected_idx = (self.selected_idx + 1) % self.candidates.len();
        }
    }

    pub fn rotate_prev(&mut self) {
        if !self.candidates.is_empty() {
            if self.selected_idx == 0 {
                self.selected_idx = self.candidates.len() - 1;
            } else {
                self.selected_idx -= 1;
            }
        }
    }

    pub fn insert_str(&mut self, s: &str) {
        self.input.insert(self.point, s);
        self.point += s.len();
    }

    pub fn delete_backward(&mut self) {
        if self.point > 0 {
            let prev = self.input.prev_char_boundary(self.point);
            self.input.delete(prev, self.point);
            self.point = prev;
        }
    }

    pub fn delete_forward(&mut self) {
        if self.point < self.input.len() {
            let next = self.input.next_char_boundary(self.point);
            self.input.delete(self.point, next);
        }
    }

    pub fn kill_to_end(&mut self) {
        if self.point < self.input.len() {
            self.input.delete(self.point, self.input.len());
        }
    }

    pub fn backward_char(&mut self) {
        self.point = self.input.prev_char_boundary(self.point);
    }

    pub fn forward_char(&mut self) {
        self.point = self.input.next_char_boundary(self.point);
    }

    pub fn beginning_of_line(&mut self) {
        self.point = 0;
    }

    pub fn end_of_line(&mut self) {
        self.point = self.input.len();
    }

    /// True when Backspace should delete an entire path segment instead of one char.
    pub fn should_backspace_updir(&self) -> bool {
        if !self.mode.is_path_mode() || self.point != self.input.len() || self.point == 0 {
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
        let before = &val[..self.point.min(val.len())];
        let trimmed = before.strip_suffix('/').unwrap_or(before);
        if let Some(slash) = trimmed.rfind('/') {
            let new_end = slash + 1;
            self.input.delete(new_end, self.point);
            self.point = new_end;
            true
        } else {
            false
        }
    }

    pub fn backward_kill_word(&mut self) {
        let end = self.point;
        let mut p = end;
        while p > 0 {
            let prev = self.input.prev_char_boundary(p);
            if let Some(c) = self.input.char_at(prev)
                && c.is_alphanumeric()
            {
                break;
            }
            p = prev;
        }
        while p > 0 {
            let prev = self.input.prev_char_boundary(p);
            if let Some(c) = self.input.char_at(prev)
                && !c.is_alphanumeric()
            {
                break;
            }
            p = prev;
        }
        if p < end {
            self.input.delete(p, end);
            self.point = p;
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
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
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
        let tmp = path.with_extension("tmp");
        fs::write(&tmp, out.as_bytes())?;
        match fs::rename(&tmp, path) {
            Ok(()) => Ok(()),
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                Err(e)
            }
        }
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
pub fn flex_score(query: &str, candidate: &str) -> Option<i32> {
    if query.is_empty() {
        return Some(0);
    }
    let q_low = query.to_lowercase();
    let c_low = candidate.to_lowercase();
    if c_low == q_low {
        return Some(10_000 + if candidate == query { 100 } else { 0 });
    }
    if c_low.starts_with(&q_low) {
        let bonus = if candidate.starts_with(query) { 50 } else { 0 };
        return Some(5_000 + bonus - candidate.len() as i32);
    }
    if let Some(pos) = c_low.find(&q_low) {
        return Some(2_000 - (pos as i32) * 2 - candidate.len() as i32);
    }

    // Flex ordered subsequence matching: prefer word-boundary matches over mid-word ones.
    let q_chars: Vec<char> = q_low.chars().collect();
    let c_chars: Vec<char> = c_low.chars().collect();
    let is_boundary = |i: usize| -> bool {
        i == 0 || matches!(c_chars[i - 1], '-' | '_' | '/' | '.' | ' ')
    };
    let mut pos = 0usize;
    let mut score = 0i32;
    let mut prev_match: Option<usize> = None;

    for &qc in &q_chars {
        let mut chosen: Option<usize> = None;
        let mut first_any: Option<usize> = None;
        for ci in pos..c_chars.len() {
            if c_chars[ci] == qc {
                if first_any.is_none() {
                    first_any = Some(ci);
                }
                if is_boundary(ci) || prev_match == Some(ci.saturating_sub(1)) && ci > 0 {
                    chosen = Some(ci);
                    break;
                }
            }
        }
        let Some(ci) = chosen.or(first_any) else {
            return None;
        };
        score += 10;
        if ci == 0 {
            score += 40;
        } else if is_boundary(ci) {
            score += 35;
        }
        if ci > 0 && prev_match == Some(ci - 1) {
            score += 15;
        }
        prev_match = Some(ci);
        pos = ci + 1;
    }

    Some(score - (candidate.len() as i32) / 2)
}

pub fn flex_filter(query: &str, items: Vec<CompletionCandidate>) -> Vec<CompletionCandidate> {
    if query.is_empty() {
        return items;
    }
    let mut scored: Vec<(i32, usize, CompletionCandidate)> = items
        .into_iter()
        .enumerate()
        .filter_map(|(idx, cand)| {
            flex_score(query, &cand.display).map(|s| (s, idx, cand))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.into_iter().map(|(_, _, c)| c).collect()
}

pub fn longest_common_prefix(items: &[String]) -> String {
    let Some(first) = items.first() else {
        return String::new();
    };
    let mut prefix = first.clone();
    for item in &items[1..] {
        let mut len = 0;
        for (a, b) in prefix.chars().zip(item.chars()) {
            if a == b {
                len += a.len_utf8();
            } else {
                break;
            }
        }
        prefix.truncate(len);
        if prefix.is_empty() {
            break;
        }
    }
    prefix
}

pub fn complete_path_fido(
    input: &str,
    base_dir: &Path,
    include_current: bool,
) -> Vec<CompletionCandidate> {
    let expanded = expand_tilde(input);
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

    let make_value = |display: &str| {
        if dir == PathBuf::from(".") && !expanded.starts_with("./") {
            display.to_string()
        } else {
            let base = dir.to_string_lossy();
            if base.ends_with('/') {
                format!("{base}{display}")
            } else {
                format!("{base}/{display}")
            }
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
        if !query.starts_with('.') && name.starts_with('.') {
            continue;
        }
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let suffix = if is_dir { "/" } else { "" };
        let display = format!("{name}{suffix}");
        let value = make_value(&display);
        items.push(CompletionCandidate { display, value });
    }
    items.sort_by(|a, b| a.display.to_lowercase().cmp(&b.display.to_lowercase()));
    flex_filter(&query, items)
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