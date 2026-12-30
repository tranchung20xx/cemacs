use std::borrow::Cow;

/// A UTF-8 byte-based gap buffer with a lazily-rebuilt line-start index.
///
/// Logical byte indices are in `0..=self.len()` and must fall on UTF-8
/// character boundaries for edits and slicing.
#[derive(Debug, Clone)]
pub struct GapBuffer {
    buf: Vec<u8>,
    gap_start: usize,
    gap_end: usize,
    /// Byte offset of the beginning of each line (`line_starts[0] == 0`).
    line_starts: Vec<usize>,
    /// Line index from which `line_starts` needs rebuilding (`None` = clean).
    dirty_from_line: Option<usize>,
}

impl Default for GapBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl GapBuffer {
    pub fn new() -> Self {
        Self::with_capacity(64)
    }

    pub fn with_capacity(cap: usize) -> Self {
        let cap = cap.max(16);
        Self {
            buf: vec![0; cap],
            gap_start: 0,
            gap_end: cap,
            line_starts: vec![0],
            dirty_from_line: None,
        }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Self {
        let bytes = s.as_bytes();
        let extra = 64;
        let mut buf = vec![0; bytes.len() + extra];
        buf[..bytes.len()].copy_from_slice(bytes);
        let mut gb = Self {
            buf,
            gap_start: bytes.len(),
            gap_end: bytes.len() + extra,
            line_starts: vec![0],
            dirty_from_line: Some(0),
        };
        gb.ensure_line_index();
        gb
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.buf.len() - (self.gap_end - self.gap_start)
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    #[inline]
    fn gap_len(&self) -> usize {
        self.gap_end - self.gap_start
    }

    #[inline]
    pub fn byte_at(&self, pos: usize) -> u8 {
        debug_assert!(pos < self.len());
        if pos < self.gap_start {
            self.buf[pos]
        } else {
            self.buf[pos + self.gap_len()]
        }
    }

    pub fn is_char_boundary(&self, pos: usize) -> bool {
        if pos == 0 || pos == self.len() {
            return true;
        }
        if pos > self.len() {
            return false;
        }
        // In UTF-8, continuation bytes have top two bits 10xxxxxx (i.e. i8 < -64).
        (self.byte_at(pos) as i8) >= -64
    }

    fn move_gap(&mut self, pos: usize) {
        assert!(pos <= self.len());
        if pos == self.gap_start {
            return;
        }
        if pos < self.gap_start {
            let count = self.gap_start - pos;
            self.buf.copy_within(pos..self.gap_start, self.gap_end - count);
            self.gap_start -= count;
            self.gap_end -= count;
        } else {
            let count = pos - self.gap_start;
            let src_start = self.gap_end;
            let src_end = self.gap_end + count;
            self.buf.copy_within(src_start..src_end, self.gap_start);
            self.gap_start += count;
            self.gap_end += count;
        }
    }

    fn reserve_gap(&mut self, needed: usize) {
        if self.gap_len() >= needed {
            return;
        }
        let logical_len = self.len();
        let new_cap = (logical_len + needed).max(self.buf.len() * 2).max(64);
        let grow = new_cap - self.buf.len();
        let mut new_buf = vec![0; new_cap];
        new_buf[..self.gap_start].copy_from_slice(&self.buf[..self.gap_start]);
        let after_len = self.buf.len() - self.gap_end;
        let new_gap_end = new_cap - after_len;
        new_buf[new_gap_end..].copy_from_slice(&self.buf[self.gap_end..]);
        self.buf = new_buf;
        self.gap_end = self.gap_end + grow;
        debug_assert_eq!(self.gap_end, new_gap_end);
        debug_assert_eq!(self.len(), logical_len);
    }

    fn mark_dirty_at(&mut self, pos: usize) {
        let approx_line = if let Some(existing) = self.dirty_from_line {
            let line = self.find_line_in_prefix(pos, existing);
            existing.min(line)
        } else {
            self.byte_to_line_raw(pos)
        };
        self.dirty_from_line = Some(approx_line);
    }

    fn find_line_in_prefix(&self, pos: usize, limit_line: usize) -> usize {
        let end = (limit_line + 1).min(self.line_starts.len());
        match self.line_starts[..end].binary_search(&pos) {
            Ok(idx) => idx,
            Err(idx) => idx.saturating_sub(1),
        }
    }

    fn byte_to_line_raw(&self, pos: usize) -> usize {
        let pos = pos.min(self.len());
        match self.line_starts.binary_search(&pos) {
            Ok(idx) => idx,
            Err(idx) => idx.saturating_sub(1),
        }
    }

    fn ensure_line_index(&mut self) {
        let Some(from_line) = self.dirty_from_line.take() else {
            return;
        };
        let from_line = from_line.min(self.line_starts.len().saturating_sub(1));
        let start_byte = self.line_starts[from_line];
        self.line_starts.truncate(from_line + 1);

        let total = self.len();
        if start_byte < self.gap_start {
            for (i, &b) in self.buf[start_byte..self.gap_start].iter().enumerate() {
                if b == b'\n' {
                    self.line_starts.push(start_byte + i + 1);
                }
            }
            let after_start = self.gap_end;
            let after_end = self.buf.len();
            let base = self.gap_start;
            for (i, &b) in self.buf[after_start..after_end].iter().enumerate() {
                if b == b'\n' {
                    self.line_starts.push(base + i + 1);
                }
            }
        } else {
            let off = start_byte + self.gap_len();
            let end = self.buf.len();
            for (i, &b) in self.buf[off..end].iter().enumerate() {
                if b == b'\n' {
                    self.line_starts.push(start_byte + i + 1);
                }
            }
        }

        // In case trailing newline doesn't exceed total, line_starts always ends <= total.
        debug_assert!(*self.line_starts.last().unwrap() <= total);
    }

    pub fn insert(&mut self, pos: usize, s: &str) {
        if s.is_empty() {
            return;
        }
        assert!(pos <= self.len(), "insert out of bounds");
        assert!(self.is_char_boundary(pos), "insert not on char boundary");

        self.mark_dirty_at(pos);
        self.reserve_gap(s.len());
        self.move_gap(pos);
        let bytes = s.as_bytes();
        self.buf[self.gap_start..self.gap_start + bytes.len()].copy_from_slice(bytes);
        self.gap_start += bytes.len();
    }

    pub fn delete(&mut self, start: usize, end: usize) -> String {
        if start >= end {
            return String::new();
        }
        assert!(end <= self.len(), "delete out of bounds");
        assert!(self.is_char_boundary(start), "delete start not on char boundary");
        assert!(self.is_char_boundary(end), "delete end not on char boundary");

        let removed = self.slice_to_string(start, end);
        self.mark_dirty_at(start);
        self.move_gap(start);
        self.gap_end += end - start;
        removed
    }

    pub fn slice_to_string(&self, start: usize, end: usize) -> String {
        if start >= end {
            return String::new();
        }
        assert!(end <= self.len(), "slice out of bounds");
        let mut out = Vec::with_capacity(end - start);
        if end <= self.gap_start {
            out.extend_from_slice(&self.buf[start..end]);
        } else if start >= self.gap_start {
            let gl = self.gap_len();
            out.extend_from_slice(&self.buf[start + gl..end + gl]);
        } else {
            out.extend_from_slice(&self.buf[start..self.gap_start]);
            let rest = end - self.gap_start;
            out.extend_from_slice(&self.buf[self.gap_end..self.gap_end + rest]);
        }
        String::from_utf8(out).expect("gap buffer must contain valid UTF-8")
    }

    pub fn as_cow(&self) -> Cow<'_, str> {
        if self.gap_start == self.len() {
            Cow::Borrowed(
                std::str::from_utf8(&self.buf[..self.gap_start])
                    .expect("gap buffer must contain valid UTF-8"),
            )
        } else if self.gap_start == 0 {
            Cow::Borrowed(
                std::str::from_utf8(&self.buf[self.gap_end..])
                    .expect("gap buffer must contain valid UTF-8"),
            )
        } else {
            Cow::Owned(self.slice_to_string(0, self.len()))
        }
    }

    #[allow(clippy::inherent_to_string)]
    pub fn to_string(&self) -> String {
        self.slice_to_string(0, self.len())
    }

    pub fn prev_char_boundary(&self, pos: usize) -> usize {
        if pos == 0 {
            return 0;
        }
        let mut p = pos.min(self.len()) - 1;
        while p > 0 && !self.is_char_boundary(p) {
            p -= 1;
        }
        p
    }

    pub fn next_char_boundary(&self, pos: usize) -> usize {
        let len = self.len();
        if pos >= len {
            return len;
        }
        let mut p = pos + 1;
        while p < len && !self.is_char_boundary(p) {
            p += 1;
        }
        p
    }

    pub fn char_at(&self, pos: usize) -> Option<char> {
        if pos >= self.len() {
            return None;
        }
        let next = self.next_char_boundary(pos);
        self.slice_to_string(pos, next).chars().next()
    }

    pub fn char_before(&self, pos: usize) -> Option<char> {
        if pos == 0 {
            return None;
        }
        let prev = self.prev_char_boundary(pos);
        self.slice_to_string(prev, pos).chars().next()
    }

    pub fn line_count(&mut self) -> usize {
        self.ensure_line_index();
        self.line_starts.len()
    }

    pub fn line_start(&mut self, line: usize) -> usize {
        self.ensure_line_index();
        let line = line.min(self.line_starts.len() - 1);
        self.line_starts[line]
    }

    /// Byte range `(start, end_without_newline)` for `line`.
    pub fn line_range(&mut self, line: usize) -> (usize, usize) {
        self.ensure_line_index();
        let last = self.line_starts.len() - 1;
        let line = line.min(last);
        let start = self.line_starts[line];
        let end = if line < last {
            self.line_starts[line + 1] - 1 // exclude '\n'
        } else {
            self.len()
        };
        (start, end)
    }

    /// Full byte range `(start, end_including_newline)` for `line`.
    pub fn line_range_with_nl(&mut self, line: usize) -> (usize, usize) {
        self.ensure_line_index();
        let last = self.line_starts.len() - 1;
        let line = line.min(last);
        let start = self.line_starts[line];
        let end = if line < last {
            self.line_starts[line + 1]
        } else {
            self.len()
        };
        (start, end)
    }

    pub fn line_text(&mut self, line: usize) -> String {
        let (s, e) = self.line_range(line);
        self.slice_to_string(s, e)
    }

    pub fn byte_to_line(&mut self, pos: usize) -> usize {
        self.ensure_line_index();
        let pos = pos.min(self.len());
        match self.line_starts.binary_search(&pos) {
            Ok(idx) => idx,
            Err(idx) => idx.saturating_sub(1),
        }
    }

    /// Returns `(line, char_col)` (both 0-indexed).
    pub fn byte_to_line_col(&mut self, pos: usize) -> (usize, usize) {
        let pos = pos.min(self.len());
        let line = self.byte_to_line(pos);
        let start = self.line_starts[line];
        let col = self.slice_to_string(start, pos).chars().count();
        (line, col)
    }

    /// Converts 0-indexed `(line, char_col)` to a valid UTF-8 byte offset,
    /// clamping to line bounds.
    pub fn line_col_to_byte(&mut self, line: usize, col: usize) -> usize {
        let (start, end) = self.line_range(line);
        if col == 0 {
            return start;
        }
        let text = self.slice_to_string(start, end);
        let mut cur_byte = start;
        for (i, ch) in text.chars().enumerate() {
            if i == col {
                return cur_byte;
            }
            cur_byte += ch.len_utf8();
        }
        end
    }
}