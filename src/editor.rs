use std::path::{Path, PathBuf};

use crate::buffer::{Buffer, BufferId};
use crate::clipboard::Clipboard;
use crate::commands;
use crate::keymap::{
    self, CommandId, Key, KeyStroke, Keymap, Lookup, format_key_seq,
};
use crate::killring::KillRing;
use crate::layout::{self, ViewMetrics};
use crate::minibuffer::{History, Minibuffer, MinibufferMode};
use crate::modes::ModeId;
use crate::theme::Theme;
use crate::search::{ISearchState, QueryReplaceState};
use crate::window::{Divider, Rect, SplitDir, Window, WindowId, WindowNode};

/// Upper bound for prefix-argument repetition counts so huge `C-u`/numeric
/// prefixes cannot overflow or trigger enormous allocations/loops.
pub const MAX_PREFIX_COUNT: i64 = 100_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefixArg {
    /// `C-u` repeated `power` times (4, 16, 64, ...).
    Universal(u32),
    /// Explicit numeric argument (`M-5`, `C-u 12`, etc.).
    Numeric(i64),
    /// Negative sign (`M--` or `C-u -`).
    Negative,
}

impl PrefixArg {
    pub fn count(self) -> i64 {
        match self {
            PrefixArg::Universal(p) => 4_i64
                .saturating_pow(p)
                .min(MAX_PREFIX_COUNT),
            PrefixArg::Numeric(n) => n.clamp(-MAX_PREFIX_COUNT, MAX_PREFIX_COUNT),
            PrefixArg::Negative => -1,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyLookup {
    Command(CommandId),
    Prefix,
    Unbound,
}

pub struct Editor {
    pub buffers: Vec<Buffer>,
    /// Safety fallback if an invariant violation ever empties `buffers`.
    pub(crate) fallback_buffer: Buffer,
    /// Buffer ids ordered by most recent use (front = current/most recent).
    pub recent_buffers: Vec<BufferId>,
    pub next_buffer_id: usize,
    pub windows: WindowNode,
    pub next_window_id: usize,
    pub active_window: WindowId,
    pub kill_ring: KillRing,
    pub snippets: crate::snippet::SnippetBook,
    pub clipboard: Clipboard,
    pub clipboard_last: Option<String>,
    pub global_keymap: Keymap,
    pub mode_keymaps: std::collections::HashMap<ModeId, Keymap>,
    pub minibuffer: Option<Minibuffer>,
    pub completion: Option<crate::completion::CompletionPopup>,
    pub history: History,
    pub history_file: Option<PathBuf>,
    pub isearch: Option<ISearchState>,
    pub query_replace: Option<QueryReplaceState>,
    pub echo_msg: Option<String>,
    pub messages: Vec<String>,
    pub pending_keys: Vec<KeyStroke>,
    pub awaiting_meta: bool,
    pub awaiting_quoted_insert: bool,
    pub awaiting_describe_key: bool,
    pub prefix_arg: Option<PrefixArg>,
    pub prefix_building: bool,
    pub last_command: Option<CommandId>,
    pub last_recenter: u8,
    pub last_search_query: String,
    pub macro_recording: Option<Vec<KeyStroke>>,
    pub last_macro: Vec<KeyStroke>,
    pub replaying_macro: bool,
    pub show_line_numbers: bool,
    pub truncate_lines: bool,
    pub delete_selection_mode: bool,
    pub whitespace_mode: bool,
    /// Guess copy/rename destination from another dired window.
    pub dired_dwim_target: bool,
    /// Test/override location for dired trash deletion; None uses XDG trash.
    pub trash_dir_override: Option<PathBuf>,
    pub cursor_visible: bool,
    pub theme: Theme,
    pub theme_name: String,
    pub compilation: Option<crate::compile::CompilationState>,
    pub tags: Option<crate::tags::TagTable>,
    pub tag_mark_stack: Vec<(BufferId, usize)>,
    pub term_width: u16,
    pub term_height: u16,
    pub quit: bool,
    pub suspend: bool,
}

impl Editor {
    pub fn new(width: u16, height: u16) -> Self {
        let scratch_id = BufferId(1);
        let mut fallback = Buffer::new(BufferId(0), "*scratch*");
        fallback.set_major_mode(ModeId::Fundamental);
        let mut scratch = Buffer::new(scratch_id, "*scratch*");
        scratch.set_major_mode(ModeId::Fundamental);
        scratch.set_content(
            ";; This buffer is for text that is not saved.\n\
             ;; Try C-x C-f to open a file, M-x for commands, C-h b for bindings.\n\n",
        );

        let point_pin = scratch.alloc_pin(scratch.point);
        let top_pin = scratch.alloc_pin(0);
        let win_id = WindowId(1);
        let win = Window::new(win_id, scratch_id, point_pin, top_pin);

        let mut snippets = crate::snippet::SnippetBook::builtin();
        if let Some(path) = crate::config::snippets_file_path() {
            let _ = snippets.load_user_from(&path);
        }
        let mut ed = Self {
            buffers: vec![scratch],
            fallback_buffer: fallback,
            recent_buffers: vec![scratch_id],
            next_buffer_id: 2,
            windows: WindowNode::single(win),
            next_window_id: 2,
            active_window: win_id,
            kill_ring: KillRing::default(),
            snippets,
            // Isolated in-memory clipboard by default (tests/embedding); the
            // `main` binary enables the system clipboard explicitly.
            clipboard: Clipboard::memory(None),
            clipboard_last: None,
            global_keymap: keymap::default_global_keymap(),
            mode_keymaps: keymap::default_mode_keymaps(),
            minibuffer: None,
            completion: None,
            history: History::default(),
            history_file: None,
            isearch: None,
            query_replace: None,
            echo_msg: None,
            messages: Vec::new(),
            pending_keys: Vec::new(),
            awaiting_meta: false,
            awaiting_quoted_insert: false,
            awaiting_describe_key: false,
            prefix_arg: None,
            prefix_building: false,
            last_command: None,
            last_recenter: 0,
            last_search_query: String::new(),
            macro_recording: None,
            last_macro: Vec::new(),
            replaying_macro: false,
            show_line_numbers: true,
            truncate_lines: false,
            delete_selection_mode: true,
            whitespace_mode: true,
            dired_dwim_target: true,
            trash_dir_override: None,
            cursor_visible: true,
            theme: Theme::gruber_darker(),
            theme_name: "gruber-darker".to_string(),
            compilation: None,
            tags: None,
            tag_mark_stack: Vec::new(),
            term_width: width.max(20),
            term_height: height.max(4),
            quit: false,
            suspend: false,
        };
        ed.layout();
        ed
    }

    pub fn resize(&mut self, width: u16, height: u16) {
        self.term_width = width.max(20);
        self.term_height = height.max(4);
        self.layout();
        self.ensure_active_visible();
    }

    pub fn layout(&mut self) -> Vec<Divider> {
        let mut dividers = Vec::new();
        let area = Rect {
            x: 0,
            y: 0,
            width: self.term_width,
            height: self.term_height.saturating_sub(1),
        };
        self.windows.compute_layout(area, &mut dividers);
        dividers
    }

    pub fn alloc_buffer_id(&mut self) -> BufferId {
        let id = BufferId(self.next_buffer_id);
        self.next_buffer_id += 1;
        id
    }

    pub fn alloc_window_id(&mut self) -> WindowId {
        let id = WindowId(self.next_window_id);
        self.next_window_id += 1;
        id
    }

    pub fn active_buffer_id(&self) -> BufferId {
        self.windows
            .find(self.active_window)
            .map(|w| w.buffer_id)
            .or_else(|| self.buffers.first().map(|b| b.id))
            .unwrap_or(self.fallback_buffer.id)
    }

    pub fn active_buffer(&self) -> &Buffer {
        let id = self.active_buffer_id();
        self.buffers
            .iter()
            .find(|b| b.id == id)
            .or_else(|| self.buffers.first())
            .unwrap_or(&self.fallback_buffer)
    }

    pub fn active_buffer_mut(&mut self) -> &mut Buffer {
        let id = self.active_buffer_id();
        let idx = self
            .buffers
            .iter()
            .position(|b| b.id == id)
            .or(if self.buffers.is_empty() { None } else { Some(0) });
        if let Some(buf) = idx.and_then(|i| self.buffers.get_mut(i)) {
            return buf;
        }
        &mut self.fallback_buffer
    }

    /// Save the selected buffer's point into its window. Called before the
    /// window stops being selected; while selected, `Buffer.point` is the
    /// sole authoritative cursor.
    pub fn save_active_point_to_window(&mut self) {
        let pt = self.active_buffer().point;
        let Some((buf_id, point_pin)) = self
            .windows
            .find(self.active_window)
            .map(|w| (w.buffer_id, w.point_pin))
        else {
            return;
        };
        if let Some(buf) = self.buffers.iter_mut().find(|b| b.id == buf_id) {
            buf.set_pin(point_pin, pt);
        }
    }

    /// Make the selected window's saved point the buffer's current point.
    pub fn restore_active_point_from_window(&mut self) {
        let Some((buf_id, point_pin)) = self
            .windows
            .find(self.active_window)
            .map(|w| (w.buffer_id, w.point_pin))
        else {
            return;
        };
        if let Some(buf) = self.buffers.iter_mut().find(|b| b.id == buf_id) {
            let pt = buf.pin(point_pin);
            buf.point = pt.min(buf.text.len_chars());
        }
    }

    pub fn active_window_top(&self) -> usize {
        let Some(w) = self.windows.find(self.active_window) else {
            return 0;
        };
        let Some(buf) = self.buffers.iter().find(|b| b.id == w.buffer_id) else {
            return 0;
        };
        buf.pin(w.top_pin).min(buf.text.len_chars())
    }

    pub fn set_active_window_top(&mut self, pos: usize) {
        let Some((buf_id, top_pin)) = self
            .windows
            .find(self.active_window)
            .map(|w| (w.buffer_id, w.top_pin))
        else {
            return;
        };
        if let Some(buf) = self.buffers.iter_mut().find(|b| b.id == buf_id) {
            buf.set_pin(top_pin, pos);
        }
    }

    pub fn assign_window_to_buffer(&mut self, window_id: WindowId, buffer_id: BufferId) {
        let Some(target_point) = self
            .buffers
            .iter()
            .find(|b| b.id == buffer_id)
            .map(|b| b.point)
        else {
            return;
        };
        let Some(w) = self.windows.find(window_id) else {
            return;
        };
        let old_buffer_id = w.buffer_id;
        let old_point_pin = w.point_pin;
        let old_top_pin = w.top_pin;
        if let Some(old_buf) = self.buffers.iter_mut().find(|b| b.id == old_buffer_id) {
            old_buf.release_pin(old_point_pin);
            old_buf.release_pin(old_top_pin);
        }
        let Some(target_buf) = self.buffers.iter_mut().find(|b| b.id == buffer_id) else {
            return;
        };
        let new_point_pin = target_buf.alloc_pin(target_point);
        let new_top_pin = target_buf.alloc_pin(0);
        if let Some(w) = self.windows.find_mut(window_id) {
            w.buffer_id = buffer_id;
            w.point_pin = new_point_pin;
            w.top_pin = new_top_pin;
            w.hscroll = 0;
            w.goal_col = None;
        }
    }

    pub fn split_active_window(&mut self, dir: SplitDir) {
        let new_id = self.alloc_window_id();
        let Some((buf_id, point, top)) = self.windows.find(self.active_window).and_then(|w| {
            let buf = self.buffers.iter().find(|b| b.id == w.buffer_id)?;
            let len = buf.text.len_chars();
            Some((w.buffer_id, buf.point.min(len), buf.pin(w.top_pin).min(len)))
        }) else {
            return;
        };
        let Some(buf) = self.buffers.iter_mut().find(|b| b.id == buf_id) else {
            return;
        };
        let new_point_pin = buf.alloc_pin(point);
        let new_top_pin = buf.alloc_pin(top);
        self.windows
            .split(self.active_window, dir, new_id, new_point_pin, new_top_pin);
        self.layout();
    }

    /// Select another window, preserving the old window's cursor as saved
    /// state and loading the new window's saved cursor into its buffer.
    pub fn select_window(&mut self, id: WindowId) {
        if id == self.active_window {
            return;
        }
        self.save_active_point_to_window();
        self.active_window = id;
        self.restore_active_point_from_window();
        self.note_active_buffer();
    }

    /// Move the active buffer to the front of the MRU list.
    pub fn note_active_buffer(&mut self) {
        let id = self.active_buffer_id();
        self.note_recent_buffer(id);
    }

    pub fn note_recent_buffer(&mut self, id: BufferId) {
        self.recent_buffers.retain(|&b| b != id);
        self.recent_buffers.insert(0, id);
    }

    pub fn forget_recent_buffer(&mut self, id: BufferId) {
        self.recent_buffers.retain(|&b| b != id);
    }

    pub(crate) fn active_view_metrics(&mut self) -> Option<ViewMetrics> {
        let rect = self.windows.find(self.active_window)?.rect;
        let buf_id = self.active_buffer_id();
        let pt = self.active_buffer().point;
        let show_line_numbers = self.show_line_numbers;
        let truncate = self.truncate_lines;
        let buf = self.buffers.iter_mut().find(|b| b.id == buf_id)?;
        let point_line = buf.text.pos_to_line(pt);
        let tab_width = buf.tab_width;
        let gutter = layout::line_number_gutter_width(
            point_line,
            rect.text_height(),
            show_line_numbers,
        );
        Some(ViewMetrics {
            content_width: rect.width.saturating_sub(gutter),
            tab_width,
            truncate,
        })
    }

    pub fn ensure_active_visible(&mut self) {
        let buf_id = self.active_buffer_id();
        let point = self.active_buffer().point;
        let Some(view) = self.active_view_metrics() else {
            return;
        };
        let active_window = self.active_window;
        let Some(w) = self.windows.find_mut(active_window) else {
            return;
        };
        if let Some(buf) = self.buffers.iter_mut().find(|b| b.id == buf_id) {
            w.ensure_point_visible(buf, point, &view);
        }
    }

    pub fn recenter_active_window(&mut self, mode: u8) {
        let buf_id = self.active_buffer_id();
        let point = self.active_buffer().point;
        let Some(view) = self.active_view_metrics() else {
            return;
        };
        let active_window = self.active_window;
        let Some(w) = self.windows.find_mut(active_window) else {
            return;
        };
        if let Some(buf) = self.buffers.iter_mut().find(|b| b.id == buf_id) {
            w.recenter(buf, point, mode, &view);
        }
    }

    /// Point history persistence at `path` and load any existing entries.
    pub fn load_history_from(&mut self, path: &Path) {
        self.history_file = Some(path.to_path_buf());
        if let Ok(history) = History::load_from(path) {
            self.history = history;
        }
    }

    /// Persist minibuffer history if a history file is configured.
    pub fn save_history(&mut self) {
        if let Some(path) = &self.history_file {
            let _ = self.history.save_to(path);
        }
    }

    /// Push killed text onto the kill ring and mirror the newest entry to the
    /// system clipboard.
    pub fn push_kill(&mut self, text: impl Into<String>, append: bool, prepend: bool) {
        self.kill_ring.push(text, append, prepend);
        if let Some(top) = self.kill_ring.current().map(str::to_string)
            && self.clipboard.copy(&top)
        {
            self.clipboard_last = Some(top);
        }
    }

    pub fn message(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        self.messages.push(msg.clone());
        if self.messages.len() > 200 {
            self.messages.remove(0);
        }
        self.echo_msg = Some(msg);
    }

    pub fn unique_buffer_name(&self, base: &str) -> String {
        self.unique_buffer_name_excluding(base, None)
    }

    /// Return a buffer name derived from `base` that no buffer other than
    /// `exclude` uses.
    pub fn unique_buffer_name_excluding(&self, base: &str, exclude: Option<BufferId>) -> String {
        let in_use = |name: &str| {
            self.buffers
                .iter()
                .any(|b| b.name == name && Some(b.id) != exclude)
        };
        if !in_use(base) {
            return base.to_string();
        }
        for i in 2..10_000 {
            let candidate = format!("{base}<{i}>");
            if !in_use(&candidate) {
                return candidate;
            }
        }
        format!("{base}<new>")
    }

    pub fn open_file(&mut self, path: &Path) -> Result<BufferId, String> {
        if path.is_dir() {
            return self.open_directory(path);
        }
        let canon = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
        if let Some(existing) = self.buffers.iter().find(|b| {
            b.path
                .as_ref()
                .map(|p| std::fs::canonicalize(p).unwrap_or_else(|_| p.clone()) == canon)
                .unwrap_or(false)
        }) {
            let id = existing.id;
            self.switch_active_window_to_buffer(id);
            return Ok(id);
        }

        let base = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("untitled")
            .to_string();
        let name = self.unique_buffer_name(&base);
        let id = self.alloc_buffer_id();

        let buf = if path.exists() {
            Buffer::from_file(id, name, path).map_err(|e| format!("Failed to open file: {e}"))?
        } else {
            let mut b = Buffer::new(id, name);
            b.path = Some(path.to_path_buf());
            b.set_major_mode(crate::modes::detect_mode(Some(path), ""));
            self.message("(New file)");
            b
        };
        self.buffers.push(buf);
        self.switch_active_window_to_buffer(id);
        Ok(id)
    }

    pub fn open_directory(&mut self, path: &Path) -> Result<BufferId, String> {
        let canon = std::fs::canonicalize(path).map_err(|e| format!("Cannot open directory: {e}"))?;
        if let Some(existing_id) = self
            .buffers
            .iter()
            .find(|b| b.dired.as_ref().is_some_and(|d| d.dir == canon))
            .map(|b| b.id)
        {
            self.switch_active_window_to_buffer(existing_id);
            commands::dired_refresh_buffer(self);
            return Ok(existing_id);
        }

        let state = crate::dired::DiredState::new(canon.clone())
            .map_err(|e| format!("Cannot read directory: {e}"))?;
        let text = state.render_text();
        let base = canon
            .file_name()
            .and_then(|s| s.to_str())
            .map(|s| format!("{s}/"))
            .unwrap_or_else(|| "/".to_string());
        let name = self.unique_buffer_name(&base);
        let id = self.alloc_buffer_id();

        let mut buf = Buffer::new(id, name);
        buf.path = Some(canon);
        buf.set_major_mode(ModeId::Dired);
        buf.set_content(&text);
        buf.read_only = true;
        buf.dired = Some(state);
        if buf.text.line_count() > crate::dired::HEADER_LINES {
            let (s, e) = buf.text.line_range(crate::dired::HEADER_LINES);
            let line_text = buf.text.slice(s, e);
            let col = crate::dired::entry_name_col(&line_text).unwrap_or(crate::dired::NAME_COL);
            buf.point = (s + col).min(e);
        }
        self.buffers.push(buf);
        self.switch_active_window_to_buffer(id);
        Ok(id)
    }

    pub fn dired_jump_to_entry(
        &mut self,
        dir: &Path,
        target_name: Option<&str>,
    ) -> Result<BufferId, String> {
        let id = self.open_directory(dir)?;
        if let Some(target) = target_name {
            let entry_idx = self
                .active_buffer()
                .dired
                .as_ref()
                .and_then(|d| d.entries.iter().position(|e| e.name == target));
            if let Some(idx) = entry_idx {
                let line = crate::dired::HEADER_LINES + idx;
                let buf = self.active_buffer_mut();
                let (s, e) = buf.text.line_range(line);
                let line_text = buf.text.slice(s, e);
                let col = crate::dired::entry_name_col(&line_text).unwrap_or(crate::dired::NAME_COL);
                buf.point = (s + col).min(e);
                self.ensure_active_visible();
            }
        }
        Ok(id)
    }

    pub fn switch_active_window_to_buffer(&mut self, id: BufferId) {
        let window_id = self.active_window;
        self.assign_window_to_buffer(window_id, id);
        self.ensure_active_visible();
        self.note_recent_buffer(id);
    }

    pub fn get_or_create_special_buffer(&mut self, name: &str, mode: ModeId, content: &str) -> BufferId {
        let content = content.trim_end_matches('\n');
        if let Some(existing) = self.buffers.iter_mut().find(|b| b.name == name) {
            existing.read_only = false;
            existing.set_content(content);
            existing.read_only = true;
            existing.set_major_mode(mode);
            existing.id
        } else {
            let id = self.alloc_buffer_id();
            let mut b = Buffer::new(id, name);
            b.set_content(content);
            b.read_only = true;
            b.set_major_mode(mode);
            self.buffers.push(b);
            id
        }
    }

    pub fn show_special_buffer(&mut self, name: &str, mode: ModeId, content: &str) {
        let id = self.get_or_create_special_buffer(name, mode, content);
        self.switch_active_window_to_buffer(id);
    }

    pub fn compilation_running(&self) -> bool {
        self.compilation.as_ref().is_some_and(|c| c.running)
    }

    pub fn poll_compilation(&mut self) -> bool {
        commands::poll_compilation(self)
    }

    pub fn open_minibuffer(&mut self, mode: MinibufferMode, prompt: impl Into<String>, initial: &str) {
        let mut mb = Minibuffer::new(mode, prompt, initial);
        mb.base_dir = self.active_buffer_dir();
        self.minibuffer = Some(mb);
        self.completion = None;
        self.echo_msg = None;
        commands::refresh_minibuffer_completions(self);
    }

    /// Refresh any dired buffer whose directory changed externally.
    /// Returns whether at least one buffer was updated.
    pub fn poll_dired_auto_revert(&mut self) -> bool {
        commands::dired_auto_revert(self)
    }

    /// Compare every file-visiting buffer's fingerprint with the file on
    /// disk.
    /// - Unmodified buffer: reload silently and report the change.
    /// - Modified buffer: warn once and keep the user's edits.
    ///
    /// Called from the main idle loop rather than from key handling.
    pub fn check_external_change(&mut self) -> bool {
        let active_id = self.active_buffer_id();
        let ids: Vec<BufferId> = self
            .buffers
            .iter()
            .filter(|b| b.path.is_some() && b.dired.is_none())
            .map(|b| b.id)
            .collect();
        let mut changed = false;

        for id in ids {
            let Some(idx) = self.buffers.iter().position(|b| b.id == id) else {
                continue;
            };
            let disk_stamp = self.buffers[idx].disk_stamp();
            let recorded = self.buffers[idx].file_stamp;
            if disk_stamp == recorded {
                if self.buffers[idx].disk_conflict {
                    self.buffers[idx].disk_conflict = false;
                }
                continue;
            }

            if disk_stamp.is_none() {
                // File vanished from disk: remember so a later recreation is
                // noticed.
                let had_file = recorded.is_some();
                self.buffers[idx].file_stamp = None;
                if had_file {
                    self.message("File deleted on disk");
                    changed = true;
                }
                continue;
            }

            if !self.buffers[idx].modified {
                match self.buffers[idx].revert_from_disk() {
                    Ok(()) => {
                        let name = self.buffers[idx].name.clone();
                        self.message(format!("Reloaded {name} (changed on disk)"));
                        if id == active_id {
                            self.ensure_active_visible();
                        }
                        changed = true;
                    }
                    Err(e) => {
                        self.message(format!("Reload failed: {e}"));
                    }
                }
                continue;
            }

            if !self.buffers[idx].disk_conflict {
                self.buffers[idx].disk_conflict = true;
                let name = self.buffers[idx].name.clone();
                self.message(format!(
                    "{name} changed on disk, but buffer has unsaved changes (M-x revert-buffer to reload)"
                ));
                changed = true;
            }
        }
        changed
    }

    /// Directory the focused buffer belongs to. Commands that need a working
    /// directory (find-file, dired, compile, ...) resolve against this rather
    /// than the terminal's process cwd.
    pub fn active_buffer_dir(&self) -> PathBuf {
        let buf = self.active_buffer();
        if let Some(dired) = &buf.dired {
            return dired.dir.clone();
        }
        if buf.major_mode == ModeId::Compilation
            && let Some(comp) = &self.compilation
        {
            return comp.dir.clone();
        }
        if let Some(path) = &buf.path {
            let abs = if path.is_absolute() {
                path.clone()
            } else {
                std::env::current_dir()
                    .map(|cwd| cwd.join(path))
                    .unwrap_or_else(|_| path.clone())
            };
            if abs.is_dir() {
                return abs;
            }
            if let Some(parent) = abs.parent()
                && !parent.as_os_str().is_empty()
            {
                return parent.to_path_buf();
            }
        }
        std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
    }

    fn lookup_key(&self, seq: &[KeyStroke]) -> KeyLookup {
        let mode = self.active_buffer().major_mode;
        if let Some(map) = self.mode_keymaps.get(&mode) {
            match map.lookup(seq) {
                Lookup::Command(cmd) => return KeyLookup::Command(cmd),
                Lookup::Prefix(_) => return KeyLookup::Prefix,
                Lookup::Unbound => {}
            }
        }
        match self.global_keymap.lookup(seq) {
            Lookup::Command(cmd) => KeyLookup::Command(cmd),
            Lookup::Prefix(_) => KeyLookup::Prefix,
            Lookup::Unbound => KeyLookup::Unbound,
        }
    }

    pub fn handle_key(&mut self, raw_key: KeyStroke) {
        if crate::completion::handle_popup_key(self, raw_key) {
            return;
        }
        let popup_was_active = self.completion.is_some();
        self.handle_key_inner(raw_key);
        crate::completion::update_after_key(self, raw_key, popup_was_active);
    }

    fn handle_key_inner(&mut self, raw_key: KeyStroke) {
        // Record keyboard macro (skip while replaying or ending macro).
        if !self.replaying_macro
            && let Some(rec) = self.macro_recording.as_mut()
        {
            rec.push(raw_key);
        }

        // In WDired, `C-c ESC` aborts changes immediately before ESC->Meta normalization.
        if self.active_buffer().major_mode == ModeId::Wdired
            && self.pending_keys.as_slice() == [KeyStroke::ctrl('c')]
            && raw_key.code == Key::Esc
        {
            self.pending_keys.clear();
            self.echo_msg = None;
            self.execute_command(CommandId::WdiredAbortChanges, None);
            return;
        }

        // Quoted insert (`C-q`). Handle before ESC normalization so `C-q ESC`
        // inserts a literal ESC rather than starting a Meta prefix.
        if self.awaiting_quoted_insert {
            self.awaiting_quoted_insert = false;
            self.echo_msg = None;
            let s = match raw_key.code {
                Key::Char(c) if raw_key.ctrl => {
                    if c.is_ascii() {
                        let ctrl_byte = (c.to_ascii_lowercase() as u8) & 0x1f;
                        (ctrl_byte as char).to_string()
                    } else {
                        c.to_string()
                    }
                }
                Key::Char(c) => c.to_string(),
                Key::Enter => "\n".to_string(),
                Key::Tab => "\t".to_string(),
                Key::Esc => "\x1b".to_string(),
                Key::Backspace => "\x7f".to_string(),
                _ => return,
            };
            if self.active_buffer().read_only {
                self.message("Buffer is read-only");
                return;
            }
            self.active_buffer_mut().undo.break_undo_chain();
            self.active_buffer_mut().undo.push_boundary();
            commands::delete_region_if_active(self);
            self.active_buffer_mut().insert_at_point(&s, false);
            self.active_buffer_mut().deactivate_mark();
            self.ensure_active_visible();
            return;
        }

        // `C-h k` describe-key capture (also before ESC normalization so ESC
        // can be described as a Meta prefix).
        if self.awaiting_describe_key {
            let key = if self.awaiting_meta {
                self.awaiting_meta = false;
                raw_key.with_meta()
            } else if raw_key.code == Key::Esc && !raw_key.ctrl && !raw_key.meta {
                self.awaiting_meta = true;
                self.echo_msg = Some(if self.pending_keys.is_empty() {
                    "Describe key: ESC-".to_string()
                } else {
                    format!(
                        "Describe key: {} ESC-",
                        format_key_seq(&self.pending_keys)
                    )
                });
                return;
            } else {
                raw_key
            };
            self.pending_keys.push(key);
            match self.lookup_key(&self.pending_keys) {
                KeyLookup::Prefix => {
                    self.echo_msg = Some(format!(
                        "Describe key: {}-",
                        format_key_seq(&self.pending_keys)
                    ));
                }
                KeyLookup::Command(cmd) => {
                    let seq_str = format_key_seq(&self.pending_keys);
                    self.pending_keys.clear();
                    self.awaiting_describe_key = false;
                    if let Some(spec) = keymap::command_spec(cmd) {
                        self.message(format!("{seq_str} runs {} — {}", spec.name, spec.doc));
                    }
                }
                KeyLookup::Unbound => {
                    let seq_str = format_key_seq(&self.pending_keys);
                    self.pending_keys.clear();
                    self.awaiting_describe_key = false;
                    self.message(format!("{seq_str} is undefined"));
                }
            }
            return;
        }

        // Normalize ESC prefix -> Meta on the next key.
        let key = if self.awaiting_meta {
            self.awaiting_meta = false;
            raw_key.with_meta()
        } else if raw_key.code == Key::Esc && !raw_key.ctrl && !raw_key.meta {
            if self.isearch.is_some() {
                // In isearch, standalone ESC exits search keeping point.
                self.isearch = None;
                self.message("Mark saved where search started");
                return;
            }
            self.awaiting_meta = true;
            self.echo_msg = Some(if self.pending_keys.is_empty() {
                "ESC-".to_string()
            } else {
                format!("{} ESC-", format_key_seq(&self.pending_keys))
            });
            return;
        } else {
            raw_key
        };

        // Global quit cancels minibuffer/isearch/query-replace/prefix, unless
        // the pending key sequence plus C-g is an explicitly bound command
        if key == KeyStroke::ctrl('g') {
            let mut seq = self.pending_keys.clone();
            seq.push(key);
            let is_bound = !self.pending_keys.is_empty()
                && matches!(self.lookup_key(&seq), KeyLookup::Command(_));
            if !is_bound {
                self.handle_quit();
                return;
            }
        }

        // Active minibuffer.
        if self.minibuffer.is_some() {
            commands::handle_minibuffer_key(self, key);
            return;
        }

        // Active incremental search.
        if self.isearch.is_some() {
            commands::handle_isearch_key(self, key);
            return;
        }

        // Active query-replace.
        if self.query_replace.is_some() {
            commands::handle_query_replace_key(self, key);
            return;
        }

        // Building numeric / universal prefix arg (`C-u` or `M-0..9`).
        if self.pending_keys.is_empty() && self.try_consume_prefix_arg(key) {
            return;
        }

        // Normal keymap lookup.
        self.pending_keys.push(key);
        match self.lookup_key(&self.pending_keys) {
            KeyLookup::Prefix => {
                self.echo_msg = Some(format!("{}-", format_key_seq(&self.pending_keys)));
            }
            KeyLookup::Command(cmd) => {
                self.pending_keys.clear();
                self.echo_msg = None;
                let arg = self.prefix_arg.take();
                self.prefix_building = false;
                let cmd = if cmd == CommandId::Newline
                    && key.code == Key::Enter
                    && !key.ctrl
                    && !key.meta
                    && !key.shift
                    && self.active_buffer().major_mode.auto_indents_on_ret()
                {
                    CommandId::NewlineAndIndent
                } else {
                    cmd
                };
                self.execute_command(cmd, arg);
            }
            KeyLookup::Unbound => {
                let prefix_passthrough = self.pending_keys.len() > 1
                    && matches!(
                        self.lookup_key(&self.pending_keys[..1]),
                        KeyLookup::Prefix
                    );
                if prefix_passthrough {
                    let rest: Vec<KeyStroke> = self.pending_keys[1..].to_vec();
                    self.pending_keys.clear();
                    self.echo_msg = None;
                    // Do not record the re-dispatched suffix twice in a macro.
                    let saved_recording = self.macro_recording.take();
                    for k in rest {
                        self.handle_key(k);
                    }
                    self.macro_recording = saved_recording;
                } else if self.pending_keys.len() == 1
                    && let Key::Char(c) = key.code
                    && !key.ctrl
                    && !key.meta
                {
                    self.pending_keys.clear();
                    self.echo_msg = None;
                    let arg = self.prefix_arg.take();
                    self.prefix_building = false;
                    let count = arg.map(PrefixArg::count).unwrap_or(1).unsigned_abs() as usize;
                    if count == 0 {
                        self.last_command = Some(CommandId::SelfInsert);
                    } else {
                        let s: String = std::iter::repeat_n(c, count).collect();
                        if self.active_buffer().read_only {
                            self.message("Buffer is read-only");
                        } else {
                            self.active_buffer_mut().undo.break_undo_chain();
                            let replaced = commands::delete_region_if_active(self);
                            self.active_buffer_mut()
                                .insert_at_point(&s, count == 1 && !replaced);
                            self.active_buffer_mut().deactivate_mark();
                            self.ensure_active_visible();
                            self.last_command = Some(CommandId::SelfInsert);
                        }
                    }
                } else {
                    let seq_str = format_key_seq(&self.pending_keys);
                    self.pending_keys.clear();
                    self.prefix_arg = None;
                    self.prefix_building = false;
                    self.message(format!("{seq_str} is undefined"));
                }
            }
        }
    }

    fn try_consume_prefix_arg(&mut self, key: KeyStroke) -> bool {
        if let Key::Char(c) = key.code
            && key.meta
            && !key.ctrl
        {
            if c.is_ascii_digit() {
                let d = (c as u8 - b'0') as i64;
                let arg = match self.prefix_arg {
                    Some(PrefixArg::Numeric(n)) => PrefixArg::Numeric(if n < 0 {
                        n.saturating_mul(10).saturating_sub(d)
                    } else {
                        n.saturating_mul(10).saturating_add(d)
                    }),
                    Some(PrefixArg::Negative) => PrefixArg::Numeric(-d),
                    _ => PrefixArg::Numeric(d),
                };
                self.prefix_arg = Some(arg);
                self.prefix_building = true;
                self.echo_msg = Some(format!("{} ", arg.count()));
                return true;
            }
            if c == '-' && self.prefix_arg.is_none() {
                self.prefix_arg = Some(PrefixArg::Negative);
                self.prefix_building = true;
                self.echo_msg = Some("-".to_string());
                return true;
            }
        }

        if self.prefix_building
            && let Key::Char(c) = key.code
            && !key.ctrl
            && !key.meta
        {
            if c.is_ascii_digit() {
                let d = (c as u8 - b'0') as i64;
                let arg = match self.prefix_arg {
                    Some(PrefixArg::Numeric(n)) => PrefixArg::Numeric(if n < 0 {
                        n.saturating_mul(10).saturating_sub(d)
                    } else {
                        n.saturating_mul(10).saturating_add(d)
                    }),
                    Some(PrefixArg::Negative) => PrefixArg::Numeric(-d),
                    _ => PrefixArg::Numeric(d),
                };
                self.prefix_arg = Some(arg);
                self.echo_msg = Some(format!("C-u {}", arg.count()));
                return true;
            }
            if c == '-' && matches!(self.prefix_arg, Some(PrefixArg::Universal(_))) {
                self.prefix_arg = Some(PrefixArg::Negative);
                self.echo_msg = Some("C-u -".to_string());
                return true;
            }
        }
        false
    }

    pub(crate) fn handle_quit(&mut self) {
        if let Some(is) = self.isearch.take() {
            let orig_pt = is.origin_point;
            let orig_top = is.origin_top;
            let len = self.active_buffer().text.len_chars();
            self.active_buffer_mut().point = orig_pt.min(len);
            self.save_active_point_to_window();
            self.set_active_window_top(orig_top.min(len));
            self.ensure_active_visible();
            self.message("Quit");
            return;
        }
        self.minibuffer = None;
        self.query_replace = None;
        self.pending_keys.clear();
        self.awaiting_meta = false;
        self.awaiting_quoted_insert = false;
        self.awaiting_describe_key = false;
        self.prefix_arg = None;
        self.prefix_building = false;
        self.active_buffer_mut().deactivate_mark();
        self.active_buffer_mut().undo.break_undo_chain();
        self.message("Quit");
    }

    pub fn execute_command(&mut self, cmd: CommandId, arg: Option<PrefixArg>) {
        commands::execute(self, cmd, arg);
    }
}