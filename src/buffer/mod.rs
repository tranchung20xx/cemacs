pub mod gap;
pub mod undo;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub use gap::GapBuffer;
pub use undo::{UndoEdit, UndoLog};

/// Move forward to the end of the next alphanumeric word, matching Emacs
/// `forward-word` / minibuffer word movement.
pub fn word_end(text: &GapBuffer, mut pos: usize) -> usize {
    let len = text.len();
    while pos < len {
        if let Some(c) = text.char_at(pos)
            && c.is_alphanumeric()
        {
            break;
        }
        pos = text.next_char_boundary(pos);
    }
    while pos < len {
        if let Some(c) = text.char_at(pos)
            && !c.is_alphanumeric()
        {
            break;
        }
        pos = text.next_char_boundary(pos);
    }
    pos
}

/// Move backward to the start of the previous alphanumeric word.
pub fn word_start(text: &GapBuffer, mut pos: usize) -> usize {
    while pos > 0 {
        let prev = text.prev_char_boundary(pos);
        if let Some(c) = text.char_at(prev)
            && c.is_alphanumeric()
        {
            break;
        }
        pos = prev;
    }
    while pos > 0 {
        let prev = text.prev_char_boundary(pos);
        if let Some(c) = text.char_at(prev)
            && !c.is_alphanumeric()
        {
            break;
        }
        pos = prev;
    }
    pos
}

use crate::modes::{LexState, ModeId, Span};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BufferId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PinId(pub usize);

fn shift_for_insert(p: &mut usize, pos: usize, len: usize) {
    if *p >= pos {
        *p += len;
    }
}

fn shift_for_delete(p: &mut usize, start: usize, end: usize) {
    let delta = end - start;
    if *p > end {
        *p -= delta;
    } else if *p > start {
        *p = start;
    }
}

fn adjust_pins_for_insert(pins: &mut [Option<usize>], pos: usize, len: usize) {
    for p in pins.iter_mut().flatten() {
        shift_for_insert(p, pos, len);
    }
}

fn adjust_pins_for_delete(pins: &mut [Option<usize>], start: usize, end: usize) {
    for p in pins.iter_mut().flatten() {
        shift_for_delete(p, start, end);
    }
}

fn adjust_positions_for_insert(positions: &mut [usize], pos: usize, len: usize) {
    for p in positions.iter_mut() {
        shift_for_insert(p, pos, len);
    }
}

fn adjust_positions_for_delete(positions: &mut [usize], start: usize, end: usize) {
    for p in positions.iter_mut() {
        shift_for_delete(p, start, end);
    }
}

fn adjust_for_undo_edit(pins: &mut [Option<usize>], mark_ring: &mut [usize], edit: UndoEdit) {
    match edit {
        UndoEdit::Insert { pos, len } => {
            adjust_pins_for_insert(pins, pos, len);
            adjust_positions_for_insert(mark_ring, pos, len);
        }
        UndoEdit::Delete { pos, len } => {
            let end = pos.saturating_add(len);
            adjust_pins_for_delete(pins, pos, end);
            adjust_positions_for_delete(mark_ring, pos, end);
        }
    }
}

/// Cheap file identity used to detect external changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileStamp {
    mtime: Option<SystemTime>,
    size: u64,
    #[cfg(unix)]
    inode: u64,
}

impl FileStamp {
    fn from_metadata(meta: &fs::Metadata) -> Self {
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Self {
            mtime: meta.modified().ok(),
            size: meta.len(),
            #[cfg(unix)]
            inode: meta.ino(),
        }
    }
}

/// Current stamp for `path`, following symlinks.
pub fn file_stamp(path: &Path) -> Option<FileStamp> {
    fs::metadata(path).ok().map(|m| FileStamp::from_metadata(&m))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Eol {
    #[default]
    Lf,
    CrLf,
}

#[derive(Debug, Clone)]
struct CachedLineSyntax {
    spans: Vec<Span>,
    next_state: LexState,
}

#[derive(Debug, Clone)]
pub struct Buffer {
    pub id: BufferId,
    pub name: String,
    pub path: Option<PathBuf>,
    pub text: GapBuffer,
    pub point: usize,
    pub mark: Option<usize>,
    pub mark_active: bool,
    pub mark_ring: Vec<usize>,
    pub modified: bool,
    pub read_only: bool,
    pub eol: Eol,
    pub major_mode: ModeId,
    /// Buffer-local comment prefix override; when None the major mode's
    /// default comment syntax is used.
    pub comment_prefix: Option<String>,
    pub undo: UndoLog,
    pins: Vec<Option<usize>>,
    free_pins: Vec<usize>,
    pub file_stamp: Option<FileStamp>,
    pub tab_width: usize,
    pub indent_tabs_mode: bool,
    pub fill_column: usize,
    pub dired: Option<crate::dired::DiredState>,
    /// Set when the file changed on disk while this buffer has unsaved edits,
    /// to avoid repeating the warning on every keypress.
    pub disk_conflict: bool,
    /// Monotonic revision id changed by every edit; compared with
    /// `saved_state_id` to compute `modified`.
    state_id: u64,
    saved_state_id: u64,
    /// Cached highlight spans per logical line plus the lexer state leaving
    /// that line; a prefix of the vec is always valid after an edit.
    syntax_cache: Vec<Option<CachedLineSyntax>>,
    syntax_mode: ModeId,
}

impl Buffer {
    pub fn new(id: BufferId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            path: None,
            text: GapBuffer::new(),
            point: 0,
            mark: None,
            mark_active: false,
            mark_ring: Vec::new(),
            modified: false,
            read_only: false,
            eol: Eol::Lf,
            major_mode: ModeId::Fundamental,
            comment_prefix: None,
            undo: UndoLog::new(),
            pins: Vec::new(),
            free_pins: Vec::new(),
            file_stamp: None,
            tab_width: 4,
            indent_tabs_mode: false,
            fill_column: 80,
            dired: None,
            disk_conflict: false,
            state_id: 0,
            saved_state_id: 0,
            syntax_cache: Vec::new(),
            syntax_mode: ModeId::Fundamental,
        }
    }

    /// Effective comment prefix for this buffer: the user override if set,
    /// otherwise the major mode default.
    pub fn comment_prefix(&self) -> Option<&str> {
        self.comment_prefix
            .as_deref()
            .or_else(|| self.major_mode.comment_prefix())
    }

    pub fn from_file(id: BufferId, name: impl Into<String>, path: &Path) -> io::Result<Self> {
        let raw = fs::read_to_string(path)?;
        let eol = if raw.contains("\r\n") {
            Eol::CrLf
        } else {
            Eol::Lf
        };
        let normalized = if eol == Eol::CrLf {
            raw.replace("\r\n", "\n")
        } else {
            raw
        };
        let stamp = file_stamp(path);
        let mode = crate::modes::detect_mode(Some(path), &normalized);
        let mut buf = Self::new(id, name);
        buf.path = Some(path.to_path_buf());
        buf.text = GapBuffer::from_str(&normalized);
        buf.eol = eol;
        buf.major_mode = mode;
        buf.file_stamp = stamp;
        buf.modified = false;
        buf.undo.clear();
        Ok(buf)
    }

    pub fn save(&mut self) -> io::Result<usize> {
        let path = self
            .path
            .clone()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Buffer has no file"))?;
        self.save_to(&path)
    }

    pub fn save_to(&mut self, path: &Path) -> io::Result<usize> {
        let content = self.text.to_string();
        let bytes = if self.eol == Eol::CrLf {
            content.replace('\n', "\r\n").into_bytes()
        } else {
            content.as_bytes().to_vec()
        };
        let len = bytes.len();
        crate::fsutil::atomic_write(path, &bytes)?;
        self.path = Some(path.to_path_buf());
        self.file_stamp = file_stamp(path);
        self.modified = false;
        self.saved_state_id = self.state_id;
        self.disk_conflict = false;
        self.major_mode = crate::modes::detect_mode(Some(path), &content);
        Ok(len)
    }

    /// Reload this buffer's contents from its file on disk.
    pub fn revert_from_disk(&mut self) -> io::Result<()> {
        let path = self
            .path
            .clone()
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Buffer has no file"))?;
        let fresh = Self::from_file(self.id, self.name.clone(), &path)?;
        self.text = fresh.text;
        self.eol = fresh.eol;
        self.file_stamp = fresh.file_stamp;
        self.major_mode = fresh.major_mode;
        self.modified = false;
        self.disk_conflict = false;
        self.state_id = 0;
        self.saved_state_id = 0;
        self.undo = UndoLog::new();
        self.syntax_cache.clear();
        self.syntax_mode = self.major_mode;
        let len = self.text.len();
        self.point = self.point.min(len);
        if let Some(m) = self.mark.as_mut() {
            *m = (*m).min(len);
        }
        for p in self.pins.iter_mut().flatten() {
            *p = (*p).min(len);
        }
        self.deactivate_mark();
        Ok(())
    }

    /// Current stamp of the backing file, or `None` if the file is
    /// missing/unreadable.
    pub fn disk_stamp(&self) -> Option<FileStamp> {
        self.path.as_deref().and_then(file_stamp)
    }

    pub fn set_content(&mut self, text: &str) {
        self.text = GapBuffer::from_str(text);
        self.point = 0;
        self.mark = None;
        self.mark_active = false;
        for p in self.pins.iter_mut().flatten() {
            *p = 0;
        }
        self.modified = false;
        self.state_id = 0;
        self.saved_state_id = 0;
        self.undo.clear();
        self.clear_syntax_cache();
    }

    pub fn alloc_pin(&mut self, pos: usize) -> PinId {
        let pos = pos.min(self.text.len());
        if let Some(idx) = self.free_pins.pop() {
            self.pins[idx] = Some(pos);
            PinId(idx)
        } else {
            let idx = self.pins.len();
            self.pins.push(Some(pos));
            PinId(idx)
        }
    }

    pub fn release_pin(&mut self, id: PinId) {
        debug_assert!(
            self.pins.get(id.0).is_some_and(|p| p.is_some()),
            "release_pin: pin is not live"
        );
        if let Some(slot) = self.pins.get_mut(id.0) {
            *slot = None;
        }
        self.free_pins.push(id.0);
    }

    pub fn pin(&self, id: PinId) -> usize {
        self.pins
            .get(id.0)
            .copied()
            .flatten()
            .expect("live pin")
    }

    pub fn set_pin(&mut self, id: PinId, pos: usize) {
        debug_assert!(
            self.pins.get(id.0).is_some_and(|p| p.is_some()),
            "set_pin: pin is not live"
        );
        let pos = pos.min(self.text.len());
        if let Some(slot) = self.pins.get_mut(id.0) {
            *slot = Some(pos);
        }
    }

    /// Discard all cached syntax states (call after replacing text or mode).
    pub fn clear_syntax_cache(&mut self) {
        self.syntax_cache.clear();
        self.syntax_mode = self.major_mode;
    }

    /// Invalidate cached syntax after a text edit starting at `pos`.
    fn invalidate_syntax_from(&mut self, pos: usize) {
        let line = self.text.byte_to_line(pos.min(self.text.len()));
        self.syntax_cache.truncate(line);
    }

    /// Make sure cached syntax spans exist through logical line `line`.
    fn ensure_syntax_through(&mut self, line: usize) {
        if self.syntax_mode != self.major_mode {
            self.syntax_cache.clear();
            self.syntax_mode = self.major_mode;
        }
        let line = line.min(self.text.line_count().saturating_sub(1));
        while self.syntax_cache.len() <= line {
            let line_idx = self.syntax_cache.len();
            let state = if line_idx == 0 {
                LexState::default()
            } else {
                self.syntax_cache[line_idx - 1]
                    .as_ref()
                    .map(|c| c.next_state)
                    .unwrap_or_default()
            };
            let text = self.text.line_text(line_idx);
            let (spans, next_state) =
                crate::modes::highlight_line(self.major_mode, &text, state);
            self.syntax_cache.push(Some(CachedLineSyntax { spans, next_state }));
        }
    }

    /// Return cached highlight spans for logical line `line`, filling the
    /// cache lazily from the last valid line. Uses the same per-line lexer as
    /// before but avoids re-highlighting unchanged lines every frame.
    pub fn syntax_spans_at(&mut self, line: usize) -> &[Span] {
        self.ensure_syntax_through(line);
        let line = line.min(self.text.line_count().saturating_sub(1));
        self.syntax_cache[line]
            .as_ref()
            .map(|c| c.spans.as_slice())
            .unwrap_or(&[])
    }

    /// Return the lexer state entering logical line `line`.
    pub fn syntax_state_at(&mut self, line: usize) -> LexState {
        if line == 0 {
            return LexState::default();
        }
        self.ensure_syntax_through(line - 1);
        let prev = line.min(self.text.line_count().saturating_sub(1)).saturating_sub(1);
        self.syntax_cache[prev]
            .as_ref()
            .map(|c| c.next_state)
            .unwrap_or_default()
    }

    pub fn insert(&mut self, pos: usize, s: &str, coalesce: bool) {
        if self.read_only || s.is_empty() {
            return;
        }
        let pos = pos.min(self.text.len());
        let pre_point = self.point;
        let pre_mark = self.mark;
        let pre_mark_active = self.mark_active;
        let pre_state = self.state_id;
        let new_state = pre_state.wrapping_add(1);
        self.text.insert(pos, s);
        self.state_id = new_state;
        self.invalidate_syntax_from(pos);
        self.undo.record_insert(
            pos,
            s,
            pre_point,
            pre_mark,
            pre_mark_active,
            pre_state,
            new_state,
            coalesce,
        );
        self.modified = self.state_id != self.saved_state_id;
        let inserted = s.len();
        if let Some(m) = self.mark.as_mut() {
            shift_for_insert(m, pos, inserted);
        }
        adjust_positions_for_insert(&mut self.mark_ring, pos, inserted);
        adjust_pins_for_insert(&mut self.pins, pos, inserted);
    }

    /// Replace a same-byte-length range without touching undo, state id,
    /// point, mark, or pins. Used for display-only in-place updates such as
    /// a dired mark column.
    pub fn replace_in_place(&mut self, start: usize, end: usize, replacement: &str) -> bool {
        if start > end || end > self.text.len() || replacement.len() != end - start {
            return false;
        }
        if !self.text.is_char_boundary(start) || !self.text.is_char_boundary(end) {
            return false;
        }
        self.text.delete(start, end);
        self.text.insert(start, replacement);
        self.invalidate_syntax_from(start);
        true
    }

    pub fn insert_at_point(&mut self, s: &str, coalesce: bool) {
        if self.read_only || s.is_empty() {
            return;
        }
        let pos = self.point;
        self.insert(pos, s, coalesce);
        self.point += s.len();
    }

    pub fn delete(&mut self, start: usize, end: usize) -> String {
        if self.read_only || start >= end {
            return String::new();
        }
        let end = end.min(self.text.len());
        let pre_point = self.point;
        let pre_mark = self.mark;
        let pre_mark_active = self.mark_active;
        let pre_state = self.state_id;
        let new_state = pre_state.wrapping_add(1);
        let removed = self.text.delete(start, end);
        self.state_id = new_state;
        self.invalidate_syntax_from(start);
        self.undo.record_delete(
            start,
            &removed,
            pre_point,
            pre_mark,
            pre_mark_active,
            pre_state,
            new_state,
        );
        self.modified = self.state_id != self.saved_state_id;
        let delta = end - start;
        if self.point > end {
            self.point -= delta;
        } else if self.point > start {
            self.point = start;
        }
        if let Some(m) = self.mark.as_mut() {
            shift_for_delete(m, start, end);
        }
        adjust_positions_for_delete(&mut self.mark_ring, start, end);
        adjust_pins_for_delete(&mut self.pins, start, end);
        removed
    }

    pub fn set_mark(&mut self, pos: usize) {
        let pos = pos.min(self.text.len());
        if let Some(old) = self.mark
            && old != pos
        {
            self.mark_ring.push(old);
            if self.mark_ring.len() > 16 {
                self.mark_ring.remove(0);
            }
        }
        self.mark = Some(pos);
        self.mark_active = true;
    }

    pub fn deactivate_mark(&mut self) {
        self.mark_active = false;
    }

    pub fn active_region(&self) -> Option<(usize, usize)> {
        if !self.mark_active {
            return None;
        }
        let m = self.mark?.min(self.text.len());
        let p = self.point.min(self.text.len());
        if m <= p {
            Some((m, p))
        } else {
            Some((p, m))
        }
    }

    pub fn region_bounds(&self) -> Option<(usize, usize)> {
        let m = self.mark?.min(self.text.len());
        let p = self.point.min(self.text.len());
        if m <= p {
            Some((m, p))
        } else {
            Some((p, m))
        }
    }

    /// Remove trailing spaces and tabs from every line, then delete all
    /// trailing newlines / blank lines at end of buffer. The editor shows a
    /// virtual final line for cursor placement when the result has no trailing
    /// newline. Returns the number of characters removed. Edits are recorded in
    /// the undo log.
    pub fn delete_trailing_whitespace(&mut self) -> usize {
        if self.read_only {
            return 0;
        }
        let mut removed = 0usize;
        let mut line = self.text.line_count();
        while line > 0 {
            line -= 1;
            let (s, e) = self.text.line_range(line);
            let text = self.text.slice_to_string(s, e);
            let trimmed = text.trim_end_matches([' ', '\t']);
            if trimmed.len() < text.len() {
                let removed_here = text.len() - trimmed.len();
                self.delete(s + trimmed.len(), s + text.len());
                removed += removed_here;
            }
        }

        // Delete every trailing newline; the remaining final line is the
        // buffer's last real line, and the editor presents an empty virtual
        // line after it for cursor placement.
        let text = self.text.to_string();
        let trimmed_end = text.trim_end_matches('\n').len();
        if trimmed_end < text.len() {
            let removed_here = text.len() - trimmed_end;
            self.delete(trimmed_end, text.len());
            removed += removed_here;
        }
        removed
    }

    pub fn undo(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let result = {
            let pins = &mut self.pins;
            let mark_ring = &mut self.mark_ring;
            self.undo.undo(
                &mut self.text,
                self.point,
                self.mark,
                self.mark_active,
                &mut |edit| adjust_for_undo_edit(pins, mark_ring, edit),
            )
        };
        if let Some((new_pt, new_mark, new_mark_active, new_state)) = result {
            let len = self.text.len();
            self.point = new_pt.min(len);
            self.mark = new_mark.map(|m| m.min(len));
            self.mark_active = new_mark_active;
            self.state_id = new_state;
            self.modified = self.state_id != self.saved_state_id;
            self.clear_syntax_cache();
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let result = {
            let pins = &mut self.pins;
            let mark_ring = &mut self.mark_ring;
            self.undo.redo(
                &mut self.text,
                self.point,
                self.mark,
                self.mark_active,
                &mut |edit| adjust_for_undo_edit(pins, mark_ring, edit),
            )
        };
        if let Some((new_pt, new_mark, new_mark_active, new_state)) = result {
            let len = self.text.len();
            self.point = new_pt.min(len);
            self.mark = new_mark.map(|m| m.min(len));
            self.mark_active = new_mark_active;
            self.state_id = new_state;
            self.modified = self.state_id != self.saved_state_id;
            self.clear_syntax_cache();
            true
        } else {
            false
        }
    }
}