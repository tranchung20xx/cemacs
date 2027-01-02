pub mod text;
pub mod undo;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub use text::{TextBuffer, str_byte_to_char, str_char_to_byte};
pub use undo::{UndoEdit, UndoLog};

/// Move forward to the end of the next alphanumeric word, matching Emacs
/// `forward-word` / minibuffer word movement.
pub fn word_end(text: &TextBuffer, mut pos: usize) -> usize {
    let len = text.len_chars();
    while pos < len {
        if let Some(c) = text.char_at(pos)
            && c.is_alphanumeric()
        {
            break;
        }
        pos += 1;
    }
    while pos < len {
        if let Some(c) = text.char_at(pos)
            && !c.is_alphanumeric()
        {
            break;
        }
        pos += 1;
    }
    pos
}

/// Move backward to the start of the previous alphanumeric word.
pub fn word_start(text: &TextBuffer, mut pos: usize) -> usize {
    while pos > 0 {
        if let Some(c) = text.char_before(pos)
            && c.is_alphanumeric()
        {
            break;
        }
        pos -= 1;
    }
    while pos > 0 {
        if let Some(c) = text.char_before(pos)
            && !c.is_alphanumeric()
        {
            break;
        }
        pos -= 1;
    }
    pos
}

use crate::modes::{ModeId, Span};
use crate::syntax::SyntaxState;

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
    let delta = end.saturating_sub(start);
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

/// Number of lines between cached syntect parser-state checkpoints.
pub const SYNTAX_CHECKPOINT_INTERVAL: usize = 64;

#[derive(Debug, Clone)]
pub struct Buffer {
    pub id: BufferId,
    pub name: String,
    pub path: Option<PathBuf>,
    pub text: TextBuffer,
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
    /// Flat cached highlight spans for every cached logical line; the spans
    /// for line `i` live in `syntax_line_ranges[i]`. Storing them contiguously
    /// avoids one heap allocation per line on large files.
    syntax_spans: Vec<Span>,
    syntax_line_ranges: Vec<(u32, u32)>,
    /// Syntect state entering every `SYNTAX_CHECKPOINT_INTERVAL`-th line.
    syntax_checkpoints: Vec<(usize, SyntaxState)>,
    /// State entering line `syntax_line_ranges.len()` while the cache is sequential.
    syntax_frontier: Option<SyntaxState>,
    syntax_mode: ModeId,
    /// Full-buffer string used by isearch/query-replace, built lazily and
    /// cleared on edits/mode/content replacement.
    search_snapshot: Option<String>,
}

impl Buffer {
    pub fn new(id: BufferId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            path: None,
            text: TextBuffer::new(),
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
            syntax_spans: Vec::new(),
            syntax_line_ranges: Vec::new(),
            syntax_checkpoints: Vec::new(),
            syntax_frontier: None,
            syntax_mode: ModeId::Fundamental,
            search_snapshot: None,
        }
    }

    /// Effective comment prefix for this buffer: the user override if set,
    /// otherwise the major mode default.
    pub fn comment_prefix(&self) -> Option<&str> {
        self.comment_prefix
            .as_deref()
            .or_else(|| self.major_mode.comment_prefix())
    }

    /// Load `path` into a new buffer.
    ///
    /// Non-UTF-8 files are rejected with an explicit error. CRLF line endings
    /// are normalized to `\n` in memory and the detected style is stored in
    /// [`Buffer::eol`] so `save_to` can restore it. Mixed line-ending files
    /// use their dominant style; a lone `\r` is treated as ordinary content.
    pub fn from_file(id: BufferId, name: impl Into<String>, path: &Path) -> io::Result<Self> {
        let raw = fs::read(path)?;
        let raw = String::from_utf8(raw).map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "{} is not valid UTF-8 (invalid byte at offset {})",
                    path.display(),
                    e.utf8_error().valid_up_to()
                ),
            )
        })?;
        let crlf_count = raw.matches("\r\n").count();
        let lf_only_count = raw.matches('\n').count().saturating_sub(crlf_count);
        let eol = if crlf_count > lf_only_count {
            Eol::CrLf
        } else {
            Eol::Lf
        };
        let normalized = if crlf_count > 0 {
            raw.replace("\r\n", "\n")
        } else {
            raw
        };
        let stamp = file_stamp(path);
        let mode = crate::modes::detect_mode(Some(path), &normalized);
        let mut buf = Self::new(id, name);
        buf.path = Some(path.to_path_buf());
        buf.text = TextBuffer::from(normalized.as_str());
        buf.eol = eol;
        buf.set_major_mode(mode);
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

    /// Write the buffer to `path`, using the buffer's detected EOL style.
    ///
    /// A buffer that did not previously visit a file is mode-detected from the
    /// new filename/content. For an existing file buffer the current major
    /// mode is preserved, so a mode set or changed by the user survives saves.
    pub fn save_to(&mut self, path: &Path) -> io::Result<usize> {
        let had_path = self.path.is_some();
        let eol = self.eol;
        let mut len = 0usize;
        let mut crlf_buf = String::new();
        crate::fsutil::atomic_write_with(path, |out| {
            for chunk in self.text.chunks() {
                if eol == Eol::CrLf {
                    if !chunk.contains('\n') {
                        out.write_all(chunk.as_bytes())?;
                        len += chunk.len();
                    } else {
                        crlf_buf.clear();
                        for part in chunk.split_inclusive('\n') {
                            if let Some(stripped) = part.strip_suffix('\n') {
                                crlf_buf.push_str(stripped);
                                crlf_buf.push_str("\r\n");
                            } else {
                                crlf_buf.push_str(part);
                            }
                        }
                        out.write_all(crlf_buf.as_bytes())?;
                        len += crlf_buf.len();
                    }
                } else {
                    out.write_all(chunk.as_bytes())?;
                    len += chunk.len();
                }
            }
            Ok(())
        })?;
        self.path = Some(path.to_path_buf());
        self.file_stamp = file_stamp(path);
        self.modified = false;
        self.saved_state_id = self.state_id;
        self.disk_conflict = false;
        if !had_path {
            let first_line = self.text.line_text(0);
            let mode = crate::modes::detect_mode(Some(path), &first_line);
            self.set_major_mode(mode);
        }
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
        self.set_major_mode(fresh.major_mode);
        self.modified = false;
        self.disk_conflict = false;
        self.state_id = 0;
        self.saved_state_id = 0;
        self.undo = UndoLog::new();
        self.clear_syntax_cache();
        let len = self.text.len_chars();
        self.point = self.point.min(len);
        if let Some(m) = self.mark.as_mut() {
            *m = (*m).min(len);
        }
        for m in &mut self.mark_ring {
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
        self.text = TextBuffer::from(text);
        self.point = 0;
        self.mark = None;
        self.mark_active = false;
        self.mark_ring.clear();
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
        let pos = pos.min(self.text.len_chars());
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
        // A stale/released pin falls back to the buffer start instead of panicking.
        self.pins.get(id.0).copied().flatten().unwrap_or(0)
    }

    pub fn set_pin(&mut self, id: PinId, pos: usize) {
        debug_assert!(
            self.pins.get(id.0).is_some_and(|p| p.is_some()),
            "set_pin: pin is not live"
        );
        let pos = pos.min(self.text.len_chars());
        if let Some(slot) = self.pins.get_mut(id.0) {
            *slot = Some(pos);
        }
    }

    /// Change the major mode, invalidating cached syntax spans/states when
    /// the mode actually changes.
    pub fn set_major_mode(&mut self, mode: ModeId) {
        if self.major_mode != mode {
            self.major_mode = mode;
            self.clear_syntax_cache();
        }
    }

    /// Discard all cached syntax states (call after replacing text or mode).
    pub fn clear_syntax_cache(&mut self) {
        self.syntax_spans.clear();
        self.syntax_line_ranges.clear();
        self.syntax_checkpoints.clear();
        self.syntax_frontier = None;
        self.syntax_mode = self.major_mode;
        self.search_snapshot = None;
    }

    /// Cached full-buffer text for search/query-replace; rebuilt after edits.
    pub fn search_text_snapshot(&mut self) -> &str {
        if self.search_snapshot.is_none() {
            self.search_snapshot = Some(self.text.to_string());
        }
        self.search_snapshot.as_deref().unwrap_or("")
    }

    /// Invalidate cached syntax after a text edit starting at `pos`.
    fn invalidate_syntax_from(&mut self, pos: usize) {
        let line = self.text.pos_to_line(pos.min(self.text.len_chars()));
        self.syntax_line_ranges.truncate(line);
        if let Some(&(i, j)) = self.syntax_line_ranges.last() {
            self.syntax_spans.truncate(j as usize);
            debug_assert!(i <= j);
        } else {
            self.syntax_spans.clear();
        }
        self.syntax_checkpoints.retain(|(idx, _)| *idx <= line);
        self.syntax_frontier = None;
        self.search_snapshot = None;
    }

    /// Reconstruct the syntect state entering `target_line` from the nearest
    /// checkpoint, parsing at most one checkpoint interval.
    fn reconstruct_syntax_state(&self, target_line: usize) -> SyntaxState {
        if target_line == 0 {
            return SyntaxState::default_for_mode(self.major_mode);
        }
        let (start_line, mut state) = self
            .syntax_checkpoints
            .iter()
            .rev()
            .find(|(idx, _)| *idx <= target_line)
            .map(|(idx, state)| (*idx, state.clone()))
            .unwrap_or_else(|| (0, SyntaxState::default_for_mode(self.major_mode)));
        if start_line == target_line {
            return state;
        }
        let mut line_buf = String::new();
        for line_idx in start_line..target_line {
            let chars = self.text.append_line_into(line_idx, &mut line_buf);
            if !line_buf.ends_with('\n') {
                line_buf.push('\n');
            }
            let (_, next_state) =
                crate::syntax::highlight_line_prepared(self.major_mode, &line_buf, chars, state);
            state = next_state;
        }
        state
    }

    /// Make sure cached syntax spans exist through logical line `line`.
    fn ensure_syntax_through(&mut self, line: usize) {
        if self.syntax_mode != self.major_mode {
            self.clear_syntax_cache();
        }
        let line = line.min(self.text.line_count().saturating_sub(1));
        if self.syntax_line_ranges.len() > line {
            return;
        }
        let mut state = match self.syntax_frontier.take() {
            Some(frontier) => frontier,
            None => self.reconstruct_syntax_state(self.syntax_line_ranges.len()),
        };
        let mut line_buf = String::new();
        while self.syntax_line_ranges.len() <= line {
            let line_idx = self.syntax_line_ranges.len();
            if line_idx.is_multiple_of(SYNTAX_CHECKPOINT_INTERVAL)
                && self.syntax_checkpoints.last().map(|(i, _)| *i) != Some(line_idx)
            {
                self.syntax_checkpoints.push((line_idx, state.clone()));
            }
            let chars = self.text.append_line_into(line_idx, &mut line_buf);
            if !line_buf.ends_with('\n') {
                line_buf.push('\n');
            }
            let (spans, next_state) = crate::syntax::highlight_line_prepared(
                self.major_mode,
                &line_buf,
                chars,
                state,
            );
            let start = self.syntax_spans.len() as u32;
            self.syntax_spans.extend(spans);
            let end = self.syntax_spans.len() as u32;
            self.syntax_line_ranges.push((start, end));
            state = next_state;
        }
        self.syntax_frontier = Some(state);
    }

    /// Return cached highlight spans for logical line `line`, filling the
    /// cache lazily from the last valid line with syntect's per-line parser
    /// state so unchanged lines are not re-highlighted every frame.
    pub fn syntax_spans_at(&mut self, line: usize) -> &[Span] {
        self.ensure_syntax_through(line);
        let line = line.min(self.text.line_count().saturating_sub(1));
        let (start, end) = self.syntax_line_ranges[line];
        &self.syntax_spans[start as usize..end as usize]
    }

    /// Append text without recording undo/state/modified, shifting marks and
    /// pins as a normal end-of-buffer insertion would. Used for read-only
    /// process output buffers (compilation) that must not become user-editable
    /// or record undo entries.
    pub fn append_unrecorded(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let pos = self.text.len_chars();
        self.text.insert(pos, text);
        self.invalidate_syntax_from(pos);
        let inserted = text.chars().count();
        if let Some(m) = self.mark.as_mut() {
            shift_for_insert(m, pos, inserted);
        }
        adjust_positions_for_insert(&mut self.mark_ring, pos, inserted);
        adjust_pins_for_insert(&mut self.pins, pos, inserted);
    }

    pub fn insert(&mut self, pos: usize, s: &str, coalesce: bool) {
        if self.read_only || s.is_empty() {
            return;
        }
        let pos = pos.min(self.text.len_chars());
        let pre = crate::buffer::undo::PreEditState {
            point: self.point,
            mark: self.mark,
            mark_active: self.mark_active,
            state: self.state_id,
        };
        let new_state = pre.state.wrapping_add(1);
        self.text.insert(pos, s);
        self.state_id = new_state;
        self.invalidate_syntax_from(pos);
        self.undo.record_insert(pos, s, pre, new_state, coalesce);
        self.modified = self.state_id != self.saved_state_id;
        let inserted = s.chars().count();
        if let Some(m) = self.mark.as_mut() {
            shift_for_insert(m, pos, inserted);
        }
        adjust_positions_for_insert(&mut self.mark_ring, pos, inserted);
        adjust_pins_for_insert(&mut self.pins, pos, inserted);
    }

    /// Replace a same-char-length range without touching undo, state id,
    /// point, mark, or pins. Used for display-only in-place updates such as
    /// a dired mark column.
    pub fn replace_in_place(&mut self, start: usize, end: usize, replacement: &str) -> bool {
        if start > end
            || end > self.text.len_chars()
            || replacement.chars().count() != end - start
        {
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
        self.point += s.chars().count();
    }

    pub fn delete(&mut self, start: usize, end: usize) -> String {
        if self.read_only {
            return String::new();
        }
        let len = self.text.len_chars();
        let start = start.min(len);
        let end = end.min(len);
        if start >= end {
            return String::new();
        }
        let pre = crate::buffer::undo::PreEditState {
            point: self.point,
            mark: self.mark,
            mark_active: self.mark_active,
            state: self.state_id,
        };
        let new_state = pre.state.wrapping_add(1);
        let removed = self.text.delete(start, end);
        self.state_id = new_state;
        self.invalidate_syntax_from(start);
        self.undo.record_delete(start, &removed, pre, new_state);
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
        let pos = pos.min(self.text.len_chars());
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
        let m = self.mark?.min(self.text.len_chars());
        let p = self.point.min(self.text.len_chars());
        if m <= p {
            Some((m, p))
        } else {
            Some((p, m))
        }
    }

    pub fn region_bounds(&self) -> Option<(usize, usize)> {
        let m = self.mark?.min(self.text.len_chars());
        let p = self.point.min(self.text.len_chars());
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
        for (start, end) in self.text.trailing_whitespace_ranges().into_iter().rev() {
            self.delete(start, end);
            removed += end - start;
        }

        // Delete every trailing newline; the remaining final line is the
        // buffer's last real line, and the editor presents an empty virtual
        // line after it for cursor placement.
        let trailing_newlines = self.text.trailing_newline_count();
        if trailing_newlines > 0 {
            let len = self.text.len_chars();
            self.delete(len - trailing_newlines, len);
            removed += trailing_newlines;
        }
        removed
    }

    pub fn undo(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let mut first_changed: Option<usize> = None;
        let result = {
            let pins = &mut self.pins;
            let mark_ring = &mut self.mark_ring;
            self.undo.undo(
                &mut self.text,
                self.point,
                self.mark,
                self.mark_active,
                &mut |edit| {
                    let pos = match edit {
                        UndoEdit::Insert { pos, .. } | UndoEdit::Delete { pos, .. } => pos,
                    };
                    first_changed = Some(first_changed.map_or(pos, |m| m.min(pos)));
                    adjust_for_undo_edit(pins, mark_ring, edit);
                },
            )
        };
        if let Some((new_pt, new_mark, new_mark_active, new_state)) = result {
            let len = self.text.len_chars();
            self.point = new_pt.min(len);
            self.mark = new_mark.map(|m| m.min(len));
            self.mark_active = new_mark_active;
            self.state_id = new_state;
            self.modified = self.state_id != self.saved_state_id;
            if let Some(pos) = first_changed {
                self.invalidate_syntax_from(pos);
            } else {
                self.clear_syntax_cache();
            }
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self) -> bool {
        if self.read_only {
            return false;
        }
        let mut first_changed: Option<usize> = None;
        let result = {
            let pins = &mut self.pins;
            let mark_ring = &mut self.mark_ring;
            self.undo.redo(
                &mut self.text,
                self.point,
                self.mark,
                self.mark_active,
                &mut |edit| {
                    let pos = match edit {
                        UndoEdit::Insert { pos, .. } | UndoEdit::Delete { pos, .. } => pos,
                    };
                    first_changed = Some(first_changed.map_or(pos, |m| m.min(pos)));
                    adjust_for_undo_edit(pins, mark_ring, edit);
                },
            )
        };
        if let Some((new_pt, new_mark, new_mark_active, new_state)) = result {
            let len = self.text.len_chars();
            self.point = new_pt.min(len);
            self.mark = new_mark.map(|m| m.min(len));
            self.mark_active = new_mark_active;
            self.state_id = new_state;
            self.modified = self.state_id != self.saved_state_id;
            if let Some(pos) = first_changed {
                self.invalidate_syntax_from(pos);
            } else {
                self.clear_syntax_cache();
            }
            true
        } else {
            false
        }
    }
}