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

    /// Iterate chars in `start_char..end_char` without allocating a slice string.
    pub fn chars_in_range(
        &self,
        start_char: usize,
        end_char: usize,
    ) -> impl Iterator<Item = char> + '_ {
        let len = self.len_chars();
        let start = start_char.min(len);
        let end = end_char.min(len).max(start);
        self.rope.chars_at(start).take(end - start)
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
            if chunk.is_ascii() {
                for (i, &b) in chunk.as_bytes().iter().enumerate() {
                    match b {
                        b' ' | b'\t' => {
                            if ws_start.is_none() {
                                ws_start = Some(char_pos + i);
                            }
                        }
                        b'\n' => {
                            if let Some(start) = ws_start.take() {
                                ranges.push((start, char_pos + i));
                            }
                        }
                        _ => ws_start = None,
                    }
                }
                char_pos += chunk.len();
            } else {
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
                        _ => ws_start = None,
                    }
                    char_pos += 1;
                }
            }
        }
        if let Some(start) = ws_start {
            ranges.push((start, char_pos));
        }
        ranges
    }

    /// True when the whole buffer is ASCII (and therefore byte offsets equal
    /// char offsets).
    #[inline]
    pub fn is_ascii(&self) -> bool {
        self.rope.len_bytes() == self.rope.len_chars()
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
        let all_ascii = self.is_ascii();
        let mut out = Vec::new();
        scan_literal_matches(
            slice.chunks(),
            from,
            query,
            case_insensitive,
            all_ascii,
            |m| {
                out.push(m);
                true
            },
        );
        Some(out)
    }

    /// Find all non-overlapping literal occurrences within `start_char..end_char`.
    pub fn find_literal_matches_in_range(
        &self,
        query: &str,
        start_char: usize,
        end_char: usize,
        case_insensitive: bool,
    ) -> Option<Vec<(usize, usize)>> {
        if query.is_empty() {
            return Some(Vec::new());
        }
        if case_insensitive && !query.is_ascii() {
            return None;
        }
        let len = self.len_chars();
        let start = start_char.min(len);
        let end = end_char.min(len).max(start);
        let slice = self.rope.slice(start..end);
        let all_ascii = self.is_ascii();
        let mut out = Vec::new();
        scan_literal_matches(
            slice.chunks(),
            start,
            query,
            case_insensitive,
            all_ascii,
            |m| {
                out.push(m);
                true
            },
        );
        Some(out)
    }

    /// Find the first non-overlapping literal occurrence with start >= `from_char`.
    pub fn find_literal_from(
        &self,
        query: &str,
        from_char: usize,
        case_insensitive: bool,
    ) -> Option<(usize, usize)> {
        if query.is_empty() || (case_insensitive && !query.is_ascii()) {
            return None;
        }
        let from = from_char.min(self.len_chars());
        let slice = self.rope.slice(from..);
        let all_ascii = self.is_ascii();
        let mut found = None;
        scan_literal_matches(
            slice.chunks(),
            from,
            query,
            case_insensitive,
            all_ascii,
            |m| {
                found = Some(m);
                false
            },
        );
        found
    }

    /// Find the last non-overlapping literal occurrence ending strictly before
    /// `before_char`.
    pub fn find_literal_last_ending_before(
        &self,
        query: &str,
        before_char: usize,
        case_insensitive: bool,
    ) -> Option<(usize, usize)> {
        if query.is_empty() || (case_insensitive && !query.is_ascii()) {
            return None;
        }
        let len = self.len_chars();
        let limit = before_char.min(len);
        if limit == 0 {
            return None;
        }
        let slice = self.rope.slice(..limit);
        let all_ascii = self.is_ascii();
        let mut found = None;
        scan_literal_matches(
            slice.chunks(),
            0,
            query,
            case_insensitive,
            all_ascii,
            |m| {
                if m.1 < limit {
                    found = Some(m);
                }
                true
            },
        );
        found
    }

    /// Find the last non-overlapping literal occurrence starting at or before
    /// `max_start`.
    pub fn find_literal_last_starting_at_or_before(
        &self,
        query: &str,
        max_start: usize,
        case_insensitive: bool,
    ) -> Option<(usize, usize)> {
        if query.is_empty() || (case_insensitive && !query.is_ascii()) {
            return None;
        }
        let len = self.len_chars();
        let limit = max_start
            .saturating_add(query.chars().count())
            .min(len);
        if limit == 0 {
            return None;
        }
        let slice = self.rope.slice(..limit);
        let all_ascii = self.is_ascii();
        let mut found = None;
        scan_literal_matches(
            slice.chunks(),
            0,
            query,
            case_insensitive,
            all_ascii,
            |m| {
                if m.0 <= max_start {
                    found = Some(m);
                }
                true
            },
        );
        found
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

fn find_ci_ascii_from(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    let m = needle.len();
    if m == 0 || hay.len() < m {
        return None;
    }
    let first = needle[0];
    let lower = first.to_ascii_lowercase();
    let upper = first.to_ascii_uppercase();
    let last_start = hay.len() - m;
    let mut i = from;
    while i <= last_start {
        let found = if lower == upper {
            memchr::memchr(lower, &hay[i..=last_start])?
        } else {
            memchr::memchr2(lower, upper, &hay[i..=last_start])?
        };
        let idx = i + found;
        if hay[idx..idx + m].eq_ignore_ascii_case(needle) {
            return Some(idx);
        }
        i = idx + 1;
    }
    None
}

/// Stream non-overlapping literal matches across rope chunks without building
/// a full-buffer string. `sink` returns `false` to stop scanning early.
fn scan_literal_matches<'a>(
    chunks: impl Iterator<Item = &'a str>,
    base_char: usize,
    query: &str,
    case_insensitive: bool,
    all_ascii: bool,
    mut sink: impl FnMut((usize, usize)) -> bool,
) {
    let needle = query.as_bytes();
    let m = needle.len();

    if all_ascii {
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
            let bytes = hay.as_bytes();
            if case_insensitive {
                let mut pos = 0usize;
                while let Some(start) = find_ci_ascii_from(bytes, needle, pos) {
                    let end = start + m;
                    if !sink((base + start, base + end)) {
                        return;
                    }
                    pos = end;
                }
            } else {
                for start in memchr::memmem::find_iter(bytes, needle) {
                    if !sink((base + start, base + start + m)) {
                        return;
                    }
                }
            }
            let keep_from = hay.len().saturating_sub(m - 1);
            base += keep_from;
            tail.clear();
            tail.push_str(&hay[keep_from..]);
        }
        return;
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
                if let Some(rel) = find_ci_ascii_from(hay_bytes, needle, i) {
                    let end_byte = rel + m;
                    if !sink((to_char(rel), to_char(end_byte))) {
                        return;
                    }
                    i = end_byte;
                } else {
                    break;
                }
            }
        } else {
            for (start, matched) in hay.match_indices(query) {
                if !sink((to_char(start), to_char(start + matched.len()))) {
                    return;
                }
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
}

impl fmt::Display for TextBuffer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for chunk in self.rope.chunks() {
            f.write_str(chunk)?;
        }
        Ok(())
    }
}

impl From<&str> for TextBuffer {
    fn from(s: &str) -> Self {
        Self {
            rope: Rope::from_str(s),
        }
    }
}

impl std::str::FromStr for TextBuffer {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self::from(s))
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
