use std::fmt;

use ropey::Rope;

/// A UTF-8 text buffer backed by a rope.
///
/// All positions and lengths in this API are **char offsets** (Unicode scalar
/// indices) from the start of the buffer, and all line indices are zero-based.
/// Line breaks are `\n` only, matching the editor's normalized buffer contents.
#[derive(Debug, Clone)]
pub struct TextBuffer {
    rope: Rope,
}

impl Default for TextBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl TextBuffer {
    pub fn new() -> Self {
        Self { rope: Rope::new() }
    }

    #[allow(clippy::should_implement_trait)]
    pub fn from_str(s: &str) -> Self {
        Self {
            rope: Rope::from_str(s),
        }
    }

    #[inline]
    pub fn len_chars(&self) -> usize {
        self.rope.len_chars()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.rope.len_chars() == 0
    }

    /// Borrowed chunks of the rope, for streaming scans/writes without
    /// materializing the whole buffer.
    pub fn chunks(&self) -> impl Iterator<Item = &str> + '_ {
        self.rope.chunks()
    }

    pub fn char_at(&self, pos: usize) -> Option<char> {
        self.rope.get_char(pos)
    }

    pub fn char_before(&self, pos: usize) -> Option<char> {
        if pos == 0 {
            None
        } else {
            self.rope.get_char(pos - 1)
        }
    }

    pub fn insert(&mut self, pos: usize, s: &str) {
        if s.is_empty() {
            return;
        }
        let len = self.len_chars();
        assert!(pos <= len, "insert out of bounds");
        self.rope.insert(pos, s);
    }

    pub fn delete(&mut self, start: usize, end: usize) -> String {
        if start >= end {
            return String::new();
        }
        let len = self.len_chars();
        assert!(end <= len, "delete out of bounds");
        let removed = self.rope.slice(start..end).to_string();
        self.rope.remove(start..end);
        removed
    }

    pub fn slice(&self, start: usize, end: usize) -> String {
        if start >= end {
            return String::new();
        }
        let len = self.len_chars();
        assert!(end <= len, "slice out of bounds");
        self.rope.slice(start..end).to_string()
    }

    /// Convert a byte offset into the buffer to a char offset. Byte offsets
    /// inside a multi-byte character are rounded down to that character.
    pub fn byte_to_char(&self, byte_idx: usize) -> usize {
        let max = self.rope.len_bytes();
        self.rope.byte_to_char(byte_idx.min(max))
    }

    pub fn line_count(&self) -> usize {
        self.rope.len_lines()
    }

    pub fn line_start(&self, line: usize) -> usize {
        let line = line.min(self.line_count().saturating_sub(1));
        self.rope.line_to_char(line)
    }

    /// Char range `(start, end_without_newline)` for `line`.
    pub fn line_range(&self, line: usize) -> (usize, usize) {
        let count = self.line_count();
        let last = count.saturating_sub(1);
        let line = line.min(last);
        let start = self.rope.line_to_char(line);
        let end = if line < last {
            self.rope.line_to_char(line + 1) - 1
        } else {
            self.len_chars()
        };
        (start, end)
    }

    /// Full char range `(start, end_including_newline)` for `line`.
    pub fn line_range_with_nl(&self, line: usize) -> (usize, usize) {
        let count = self.line_count();
        let last = count.saturating_sub(1);
        let line = line.min(last);
        let start = self.rope.line_to_char(line);
        let end = if line < last {
            self.rope.line_to_char(line + 1)
        } else {
            self.len_chars()
        };
        (start, end)
    }

    pub fn line_text(&self, line: usize) -> String {
        let (s, e) = self.line_range(line);
        self.slice(s, e)
    }

    /// Append the chars of a logical line (without trailing newline) into
    /// `out`, reusing its allocation. Returns the line's char length.
    pub fn append_line_into(&self, line: usize, out: &mut String) -> usize {
        out.clear();
        let (s, e) = self.line_range(line);
        if s < e {
            let slice = self.rope.slice(s..e);
            for chunk in slice.chunks() {
                out.push_str(chunk);
            }
        }
        e.saturating_sub(s)
    }

    /// Char ranges `(start, end)` of trailing spaces/tabs at the end of each
    /// line (before `\n` or at EOF), in ascending order.
    pub fn trailing_whitespace_ranges(&self) -> Vec<(usize, usize)> {
        let mut ranges = Vec::new();
        let mut char_pos = 0usize;
        let mut ws_start: Option<usize> = None;
        for chunk in self.rope.chunks() {
            for ch in chunk.chars() {
                match ch {
                    ' ' | '\t' => {
                        if ws_start.is_none() {
                            ws_start = Some(char_pos);
                        }
                    }
                    '\n' => {
                        if let Some(start) = ws_start.take() {
                            ranges.push((start, char_pos));
                        }
                    }
                    _ => {
                        ws_start = None;
                    }
                }
                char_pos += 1;
            }
        }
        if let Some(start) = ws_start {
            ranges.push((start, char_pos));
        }
        ranges
    }

    /// Find all non-overlapping literal occurrences of `query` at or after
    /// `from_char`, scanning rope chunks without materializing the buffer.
    /// Returns `None` when the query needs Unicode case-insensitive matching
    /// that is cheaper/safer through the regex snapshot path.
    pub fn find_literal_matches_from(
        &self,
        query: &str,
        from_char: usize,
        case_insensitive: bool,
    ) -> Option<Vec<(usize, usize)>> {
        if query.is_empty() {
            return Some(Vec::new());
        }
        if case_insensitive && !query.is_ascii() {
            return None;
        }
        let from = from_char.min(self.len_chars());
        let slice = self.rope.slice(from..);
        let all_ascii = self.rope.len_bytes() == self.rope.len_chars();
        literal_matches_in_chunks(slice.chunks(), from, query, case_insensitive, all_ascii)
    }

    pub fn trailing_newline_count(&self) -> usize {
        let mut count = 0usize;
        let mut pos = self.len_chars();
        while pos > 0 && self.rope.get_char(pos - 1) == Some('\n') {
            count += 1;
            pos -= 1;
        }
        count
    }

    pub fn pos_to_line(&self, pos: usize) -> usize {
        let pos = pos.min(self.len_chars());
        self.rope.char_to_line(pos)
    }

    /// Returns `(line, char_col)` (both 0-indexed).
    pub fn pos_to_line_col(&self, pos: usize) -> (usize, usize) {
        let pos = pos.min(self.len_chars());
        let line = self.pos_to_line(pos);
        let start = self.rope.line_to_char(line);
        (line, pos.saturating_sub(start))
    }

    /// Converts 0-indexed `(line, char_col)` to a buffer char offset, clamping
    /// to line bounds.
    pub fn line_col_to_pos(&self, line: usize, col: usize) -> usize {
        let (start, end) = self.line_range(line);
        start + col.min(end - start)
    }
}

fn literal_matches_in_chunks<'a>(
    chunks: impl Iterator<Item = &'a str>,
    base_char: usize,
    query: &str,
    case_insensitive: bool,
    all_ascii: bool,
) -> Option<Vec<(usize, usize)>> {
    let needle = query.as_bytes();
    let m = needle.len();
    let mut out = Vec::new();
    if all_ascii && !case_insensitive {
        // Byte offsets are char offsets when the whole rope is ASCII.
        let mut tail = String::new();
        let mut hay_buf = String::new();
        let mut base = base_char;
        for chunk in chunks {
            hay_buf.clear();
            let hay: &str = if tail.is_empty() {
                chunk
            } else {
                hay_buf.push_str(&tail);
                hay_buf.push_str(chunk);
                &hay_buf
            };
            for (start, matched) in hay.match_indices(query) {
                out.push((base + start, base + start + matched.len()));
            }
            let keep_from = hay.len().saturating_sub(m - 1);
            base += keep_from;
            tail.clear();
            tail.push_str(&hay[keep_from..]);
        }
        return Some(out);
    }
    let mut carry = String::new();
    let mut hay_buf = String::new();
    let mut boundaries: Vec<usize> = Vec::new();
    let mut carry_global_char = base_char;

    for chunk in chunks {
        hay_buf.clear();
        let hay: &str = if carry.is_empty() {
            chunk
        } else {
            hay_buf.push_str(&carry);
            hay_buf.push_str(chunk);
            &hay_buf
        };
        boundaries.clear();
        boundaries.extend(hay.char_indices().map(|(b, _)| b));
        boundaries.push(hay.len());
        let to_char = |byte: usize| -> usize {
            carry_global_char + boundaries.partition_point(|&b| b < byte)
        };

        if case_insensitive {
            let hay_bytes = hay.as_bytes();
            let mut i = 0usize;
            while i + m <= hay_bytes.len() {
                if hay_bytes[i].eq_ignore_ascii_case(&needle[0])
                    && hay_bytes[i..i + m]
                        .iter()
                        .zip(needle)
                        .all(|(a, b)| a.eq_ignore_ascii_case(b))
                {
                    out.push((to_char(i), to_char(i + m)));
                    i += m;
                } else {
                    i += 1;
                }
            }
        } else {
            for (start, matched) in hay.match_indices(query) {
                out.push((to_char(start), to_char(start + matched.len())));
            }
        }

        let keep_bytes = m.saturating_sub(1);
        let target = hay.len().saturating_sub(keep_bytes);
        let idx = boundaries.partition_point(|&b| b < target);
        let keep_from = boundaries.get(idx).copied().unwrap_or(hay.len());
        if keep_from == hay.len() {
            carry.clear();
            carry_global_char += hay.chars().count();
        } else {
            carry_global_char += hay[..keep_from].chars().count();
            carry.clear();
            carry.push_str(&hay[keep_from..]);
        }
    }
    Some(out)
}

impl fmt::Display for TextBuffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.rope.to_string())
    }
}

/// Convert a byte offset inside `line` to a char offset, rounding down to a
/// character boundary and clamping at the line length.
pub fn str_byte_to_char(line: &str, byte_idx: usize) -> usize {
    let mut b = byte_idx.min(line.len());
    while b > 0 && !line.is_char_boundary(b) {
        b -= 1;
    }
    line[..b].chars().count()
}

/// Convert a char offset inside `s` to a byte offset, clamping past the end
/// to `s.len()`.
pub fn str_char_to_byte(s: &str, char_pos: usize) -> usize {
    if s.is_ascii() {
        return char_pos.min(s.len());
    }
    s.char_indices()
        .nth(char_pos)
        .map(|(b, _)| b)
        .unwrap_or(s.len())
}
