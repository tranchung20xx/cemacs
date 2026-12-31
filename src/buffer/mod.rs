pub mod gap;
pub mod undo;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub use gap::GapBuffer;
pub use undo::UndoLog;

use crate::modes::{LexState, ModeId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BufferId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Eol {
    #[default]
    Lf,
    CrLf,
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
    pub undo: UndoLog,
    pub mtime: Option<SystemTime>,
    pub tab_width: usize,
    pub indent_tabs_mode: bool,
    pub fill_column: usize,
    pub dired: Option<crate::dired::DiredState>,
    /// Set when the file changed on disk while this buffer has unsaved edits,
    /// to avoid repeating the warning on every keypress.
    pub disk_conflict: bool,
    /// Lexer state entering each logical line, filled lazily by
    /// `syntax_state_at`; a prefix of the vec is always computed.
    syntax_cache: Vec<Option<LexState>>,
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
            undo: UndoLog::new(),
            mtime: None,
            tab_width: 4,
            indent_tabs_mode: false,
            fill_column: 80,
            dired: None,
            disk_conflict: false,
            syntax_cache: vec![Some(LexState::default())],
            syntax_mode: ModeId::Fundamental,
        }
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
        let mtime = fs::metadata(path).ok().and_then(|m| m.modified().ok());
        let mode = crate::modes::detect_mode(Some(path), &normalized);
        let mut buf = Self::new(id, name);
        buf.path = Some(path.to_path_buf());
        buf.text = GapBuffer::from_str(&normalized);
        buf.eol = eol;
        buf.major_mode = mode;
        buf.mtime = mtime;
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
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)?;
        }
        let len = bytes.len();
        fs::write(path, &bytes)?;
        self.path = Some(path.to_path_buf());
        self.mtime = fs::metadata(path).ok().and_then(|m| m.modified().ok());
        self.modified = false;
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
        self.mtime = fresh.mtime;
        self.major_mode = fresh.major_mode;
        self.modified = false;
        self.disk_conflict = false;
        self.undo = UndoLog::new();
        self.syntax_cache = vec![Some(LexState::default())];
        self.syntax_mode = self.major_mode;
        let len = self.text.len();
        self.point = self.point.min(len);
        if let Some(m) = self.mark.as_mut() {
            *m = (*m).min(len);
        }
        self.deactivate_mark();
        Ok(())
    }

    /// Current modification time of the backing file, or `None` if the file
    /// is missing/unreadable.
    pub fn disk_mtime(&self) -> Option<SystemTime> {
        self.path
            .as_ref()
            .and_then(|p| fs::metadata(p).ok())
            .and_then(|m| m.modified().ok())
    }

    pub fn set_content(&mut self, text: &str) {
        self.text = GapBuffer::from_str(text);
        self.point = 0;
        self.mark = None;
        self.mark_active = false;
        self.modified = false;
        self.undo.clear();
        self.clear_syntax_cache();
    }

    /// Discard all cached syntax states (call after replacing text or mode).
    pub fn clear_syntax_cache(&mut self) {
        self.syntax_cache = vec![Some(LexState::default())];
        self.syntax_mode = self.major_mode;
    }

    /// Invalidate syntax states after a text edit starting at `pos`.
    fn invalidate_syntax_from(&mut self, pos: usize) {
        let line = self.text.byte_to_line(pos.min(self.text.len()));
        self.syntax_cache.truncate(line + 1);
    }

    /// Return the lexer state entering logical line `line`, lazily lexing
    /// from the last cached line. This stays correct for arbitrarily long
    /// multi-line comments/strings and avoids rescanning a fixed warmup range.
    pub fn syntax_state_at(&mut self, line: usize) -> LexState {
        if self.syntax_mode != self.major_mode {
            self.syntax_cache = vec![Some(LexState::default())];
            self.syntax_mode = self.major_mode;
        }
        let line = line.min(self.text.line_count().saturating_sub(1));
        while self.syntax_cache.len() <= line {
            let next_line = self.syntax_cache.len();
            let state = self
                .syntax_cache
                .last()
                .and_then(|s| *s)
                .unwrap_or_default();
            let text = self.text.line_text(next_line.saturating_sub(1));
            let (_, next_state) =
                crate::modes::highlight_line(self.major_mode, &text, state);
            self.syntax_cache.push(Some(next_state));
        }
        self.syntax_cache[line].unwrap_or_default()
    }

    pub fn insert(&mut self, pos: usize, s: &str, coalesce: bool) {
        if self.read_only || s.is_empty() {
            return;
        }
        let pos = pos.min(self.text.len());
        let pre_point = self.point;
        let pre_mark = self.mark;
        let pre_mark_active = self.mark_active;
        self.text.insert(pos, s);
        self.invalidate_syntax_from(pos);
        self.undo.record_insert(
            pos,
            s,
            pre_point,
            pre_mark,
            pre_mark_active,
            coalesce,
        );
        self.modified = true;
        if let Some(m) = self.mark.as_mut()
            && *m >= pos
        {
            *m += s.len();
        }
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
        let removed = self.text.delete(start, end);
        self.invalidate_syntax_from(start);
        self.undo
            .record_delete(start, &removed, pre_point, pre_mark, pre_mark_active);
        self.modified = true;
        let delta = end - start;
        if self.point > end {
            self.point -= delta;
        } else if self.point > start {
            self.point = start;
        }
        if let Some(m) = self.mark.as_mut() {
            if *m > end {
                *m -= delta;
            } else if *m > start {
                *m = start;
            }
        }
        removed
    }

    pub fn set_mark(&mut self, pos: usize) {
        let pos = pos.min(self.text.len());
        if let Some(old) = self.mark {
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
        if let Some((new_pt, new_mark, new_mark_active)) = self.undo.undo(
            &mut self.text,
            self.point,
            self.mark,
            self.mark_active,
        ) {
            let len = self.text.len();
            self.point = new_pt.min(len);
            self.mark = new_mark.map(|m| m.min(len));
            self.mark_active = new_mark_active;
            self.modified = true;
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
        if let Some((new_pt, new_mark, new_mark_active)) = self.undo.redo(
            &mut self.text,
            self.point,
            self.mark,
            self.mark_active,
        ) {
            let len = self.text.len();
            self.point = new_pt.min(len);
            self.mark = new_mark.map(|m| m.min(len));
            self.mark_active = new_mark_active;
            self.modified = true;
            self.clear_syntax_cache();
            true
        } else {
            false
        }
    }
}