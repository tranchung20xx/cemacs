use regex::{Regex, RegexBuilder};

use crate::buffer::{TextBuffer, str_char_to_byte};

/// Emacs smart-case: only treat a query as case-sensitive when it contains an
/// uppercase character.
fn is_smart_case_insensitive(query: &str) -> bool {
    !query.chars().any(char::is_uppercase)
}

/// Above this buffer size, incremental search finds matches on demand and
/// keeps only the current match in `matches` (the renderer queries the
/// visible range separately).
const EAGER_MATCH_LIMIT: usize = 1_000_000;

#[inline]
fn text_char_len(text: &str) -> usize {
    if text.is_ascii() {
        text.len()
    } else {
        text.chars().count()
    }
}

fn find_regex_next(re: &Regex, text: &str, from_char: usize) -> Option<(usize, usize)> {
    let ascii = text.is_ascii();
    let from_byte = if ascii {
        from_char.min(text.len())
    } else {
        str_char_to_byte(text, from_char)
    };
    let m = re.find(&text[from_byte..])?;
    let start_byte = from_byte + m.start();
    let end_byte = from_byte + m.end();
    if ascii {
        Some((start_byte, end_byte))
    } else {
        let start_char = from_char + text[from_byte..start_byte].chars().count();
        let end_char = start_char + text[start_byte..end_byte].chars().count();
        Some((start_char, end_char))
    }
}

fn find_regex_last_matching(
    re: &Regex,
    text: &str,
    end_limit: Option<usize>,
    max_start: Option<usize>,
) -> Option<(usize, usize)> {
    let ascii = text.is_ascii();
    let mut found = None;
    let mut char_cursor = 0usize;
    let mut byte_cursor = 0usize;
    for m in re.find_iter(text) {
        if m.start() == m.end() {
            continue;
        }
        let (start_char, end_char) = if ascii {
            (m.start(), m.end())
        } else {
            let start = char_cursor + text[byte_cursor..m.start()].chars().count();
            let end = start + text[m.start()..m.end()].chars().count();
            char_cursor = end;
            byte_cursor = m.end();
            (start, end)
        };
        if let Some(limit) = end_limit {
            if end_char < limit {
                found = Some((start_char, end_char));
            } else {
                break;
            }
        } else if let Some(max_start) = max_start {
            if start_char <= max_start {
                found = Some((start_char, end_char));
            } else {
                break;
            }
        }
    }
    found
}

/// Convert sorted, non-overlapping byte ranges in `text` to char ranges in
/// one forward pass without allocating a per-char boundary table.
fn byte_ranges_to_chars(text: &str, ranges: &[(usize, usize)]) -> Vec<(usize, usize)> {
    if text.is_ascii() {
        return ranges.to_vec();
    }
    let mut out = Vec::with_capacity(ranges.len());
    let mut chars = text.char_indices();
    let mut next = chars.next();
    let mut char_idx = 0usize;
    for &(start_byte, end_byte) in ranges {
        while let Some((byte_idx, _)) = next {
            if byte_idx < start_byte {
                next = chars.next();
                char_idx += 1;
            } else {
                break;
            }
        }
        let start_char = char_idx;
        while let Some((byte_idx, _)) = next {
            if byte_idx < end_byte {
                next = chars.next();
                char_idx += 1;
            } else {
                break;
            }
        }
        out.push((start_char, char_idx));
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchDir {
    Forward,
    Backward,
}

#[derive(Debug, Clone)]
struct CompiledSearch {
    query: String,
    is_regex: bool,
    regex: Option<Regex>,
}

#[derive(Debug, Clone)]
pub struct ISearchState {
    pub dir: SearchDir,
    pub is_regex: bool,
    pub query: String,
    pub origin_point: usize,
    pub origin_top: usize,
    pub matches: Vec<(usize, usize)>,
    pub current_idx: Option<usize>,
    pub wrapped: bool,
    pub failing: bool,
    compiled: Option<CompiledSearch>,
}

impl ISearchState {
    pub fn new(dir: SearchDir, is_regex: bool, origin_point: usize, origin_top: usize) -> Self {
        Self {
            dir,
            is_regex,
            query: String::new(),
            origin_point,
            origin_top,
            matches: Vec::new(),
            current_idx: None,
            wrapped: false,
            failing: false,
            compiled: None,
        }
    }

    pub fn prompt(&self) -> String {
        let mut p = String::new();
        self.write_prompt(&mut p);
        p
    }

    /// Append the prompt to an existing scratch string without allocating.
    pub fn write_prompt(&self, p: &mut String) {
        if self.failing {
            p.push_str("Failing ");
        }
        if self.wrapped {
            p.push_str("Wrapped ");
        }
        if self.is_regex {
            p.push_str("Regexp ");
        }
        match self.dir {
            SearchDir::Forward => p.push_str("I-search: "),
            SearchDir::Backward => p.push_str("I-search backward: "),
        }
        p.push_str(&self.query);
    }

    /// True when this search can scan the rope directly without a full
    /// buffer snapshot.
    ///
    /// This fast path is restricted to ASCII literal queries. Case-insensitive
    /// matching uses bytewise ASCII folding only when the buffer itself is
    /// ASCII, so it is guaranteed to agree with the regex matcher used by
    /// query-replace; otherwise `recompute_literal` falls back to the shared
    /// regex path for Unicode smart-case folding.
    pub fn can_use_rope_search(&self) -> bool {
        !self.is_regex && self.query.is_ascii()
    }

    fn reset_recompute(&mut self) -> Option<(usize, usize)> {
        let prev_match = self.current_match();
        self.matches.clear();
        self.current_idx = None;
        self.wrapped = false;
        self.failing = false;
        prev_match
    }

    fn select_match(
        &mut self,
        matches: Vec<(usize, usize)>,
        prev_match: Option<(usize, usize)>,
        anchor: usize,
        advance_same: bool,
    ) -> Option<usize> {
        self.matches = matches;
        if self.matches.is_empty() {
            self.failing = true;
            return None;
        }
        let idx = match self.dir {
            SearchDir::Forward => {
                let start_from = if advance_same {
                    anchor
                } else {
                    prev_match.map(|(s, _)| s).unwrap_or(anchor)
                };
                if let Some(i) = self.matches.iter().position(|&(s, _)| {
                    if advance_same {
                        s >= anchor
                    } else {
                        s >= start_from
                    }
                }) {
                    i
                } else {
                    self.wrapped = true;
                    0
                }
            }
            SearchDir::Backward => {
                let start_from = if advance_same {
                    anchor
                } else {
                    prev_match.map(|(s, _)| s).unwrap_or(anchor)
                };
                if let Some(i) = self.matches.iter().rposition(|&(s, e)| {
                    if advance_same {
                        e < anchor
                    } else {
                        s <= start_from
                    }
                }) {
                    i
                } else {
                    self.wrapped = true;
                    self.matches.len() - 1
                }
            }
        };
        self.current_idx = Some(idx);
        let (s, e) = self.matches[idx];
        Some(match self.dir {
            SearchDir::Forward => e,
            SearchDir::Backward => s,
        })
    }

    fn ensure_compiled(&mut self) {
        let needs_compile = !matches!(
            &self.compiled,
            Some(c) if c.query == self.query && c.is_regex == self.is_regex
        );
        if needs_compile {
            let query = self.query.clone();
            let is_regex = self.is_regex;
            let regex = build_regex(&query, is_regex);
            self.compiled = Some(CompiledSearch {
                query,
                is_regex,
                regex,
            });
        }
    }

    fn select_single(&mut self, found: Option<(usize, usize)>, wrapped: bool) -> Option<usize> {
        let Some(m) = found else {
            self.failing = true;
            return None;
        };
        self.wrapped = wrapped;
        self.failing = false;
        self.matches.clear();
        self.matches.push(m);
        self.current_idx = Some(0);
        Some(match self.dir {
            SearchDir::Forward => m.1,
            SearchDir::Backward => m.0,
        })
    }

    pub fn recompute_literal(
        &mut self,
        buf: &TextBuffer,
        anchor: usize,
        advance_same: bool,
    ) -> Option<usize> {
        if self.query.is_empty() {
            self.reset_recompute();
            return Some(self.origin_point);
        }
        let case_insensitive = is_smart_case_insensitive(&self.query);
        if case_insensitive && !buf.is_ascii() {
            // Non-ASCII smart-case folding needs the shared regex engine.
            let text = buf.to_string();
            return self.recompute_incremental(&text, anchor, advance_same);
        }
        if buf.len_chars() <= EAGER_MATCH_LIMIT {
            let Some(matches) =
                buf.find_literal_matches_from(&self.query, 0, case_insensitive)
            else {
                let text = buf.to_string();
                return self.recompute_incremental(&text, anchor, advance_same);
            };
            let prev_match = self.reset_recompute();
            return self.select_match(matches, prev_match, anchor, advance_same);
        }
        let prev_match = self.reset_recompute();
        let query = self.query.clone();
        let mut wrapped = false;
        let found = match self.dir {
            SearchDir::Forward => {
                let threshold = if advance_same {
                    anchor
                } else {
                    prev_match.map(|(s, _)| s).unwrap_or(anchor)
                };
                match buf.find_literal_from(&query, threshold, case_insensitive) {
                    Some(m) => Some(m),
                    None => {
                        wrapped = true;
                        buf.find_literal_from(&query, 0, case_insensitive)
                    }
                }
            }
            SearchDir::Backward => {
                let find = || {
                    if advance_same {
                        buf.find_literal_last_ending_before(&query, anchor, case_insensitive)
                    } else {
                        let threshold = prev_match.map(|(s, _)| s).unwrap_or(anchor);
                        buf.find_literal_last_starting_at_or_before(
                            &query,
                            threshold,
                            case_insensitive,
                        )
                    }
                };
                match find() {
                    Some(m) => Some(m),
                    None => {
                        wrapped = true;
                        buf.find_literal_last_starting_at_or_before(
                            &query,
                            buf.len_chars(),
                            case_insensitive,
                        )
                    }
                }
            }
        };
        self.select_single(found, wrapped)
    }

    pub fn recompute(&mut self, text: &str, anchor: usize, advance_same: bool) -> Option<usize> {
        let prev_match = self.reset_recompute();
        if self.query.is_empty() {
            return Some(self.origin_point);
        }
        self.ensure_compiled();
        let raw: Vec<(usize, usize)> = if !self.is_regex
            && !is_smart_case_insensitive(&self.query)
        {
            text.match_indices(&self.query)
                .filter(|(_, m)| !m.is_empty())
                .map(|(start, m)| (start, start + m.len()))
                .collect()
        } else {
            let Some(re) = self.compiled.as_ref().and_then(|c| c.regex.as_ref()) else {
                self.failing = true;
                return None;
            };
            re.find_iter(text)
                .filter(|m| m.start() != m.end())
                .map(|m| (m.start(), m.end()))
                .collect()
        };
        let matches = byte_ranges_to_chars(text, &raw);
        self.select_match(matches, prev_match, anchor, advance_same)
    }

    /// Search incrementally, avoiding a full match list on large buffers.
    pub fn recompute_incremental(
        &mut self,
        text: &str,
        anchor: usize,
        advance_same: bool,
    ) -> Option<usize> {
        if text_char_len(text) <= EAGER_MATCH_LIMIT {
            return self.recompute(text, anchor, advance_same);
        }
        let prev_match = self.reset_recompute();
        if self.query.is_empty() {
            return Some(self.origin_point);
        }
        self.ensure_compiled();
        let Some(re) = self.compiled.as_ref().and_then(|c| c.regex.as_ref()) else {
            self.failing = true;
            return None;
        };
        let (found, wrapped) = match self.dir {
            SearchDir::Forward => {
                let threshold = if advance_same {
                    anchor
                } else {
                    prev_match.map(|(s, _)| s).unwrap_or(anchor)
                };
                match find_regex_next(re, text, threshold) {
                    Some(m) => (Some(m), false),
                    None => (find_regex_next(re, text, 0), true),
                }
            }
            SearchDir::Backward => {
                let found = if advance_same {
                    find_regex_last_matching(re, text, Some(anchor), None)
                } else {
                    let threshold = prev_match.map(|(s, _)| s).unwrap_or(anchor);
                    find_regex_last_matching(re, text, None, Some(threshold))
                };
                if found.is_some() {
                    (found, false)
                } else {
                    (find_regex_last_matching(re, text, None, Some(usize::MAX)), true)
                }
            }
        };
        self.select_single(found, wrapped && found.is_some())
    }

    /// Matches intersecting the visible char range `start..end`, used by the
    /// renderer so it does not depend on the full match list.
    pub fn matches_in_range(
        &self,
        text: &TextBuffer,
        start_char: usize,
        end_char: usize,
    ) -> Vec<(usize, usize)> {
        if self.query.is_empty() {
            return Vec::new();
        }
        let ci = is_smart_case_insensitive(&self.query);
        if !self.is_regex && self.query.is_ascii() && (!ci || text.is_ascii()) {
            return text
                .find_literal_matches_in_range(&self.query, start_char, end_char, ci)
                .unwrap_or_default();
        }
        let regex = match &self.compiled {
            Some(c) if c.query == self.query && c.is_regex == self.is_regex => c.regex.clone(),
            _ => build_regex(&self.query, self.is_regex),
        };
        let Some(re) = regex else {
            return Vec::new();
        };
        let len = text.len_chars();
        let start = start_char.min(len);
        let end = end_char.min(len).max(start);
        let slice = text.slice(start, end);
        let ascii = slice.is_ascii();
        let mut out = Vec::new();
        let mut char_cursor = 0usize;
        let mut byte_cursor = 0usize;
        for m in re.find_iter(&slice) {
            if m.start() == m.end() {
                continue;
            }
            if ascii {
                out.push((start + m.start(), start + m.end()));
            } else {
                let s = start + char_cursor + slice[byte_cursor..m.start()].chars().count();
                let end = s + slice[m.start()..m.end()].chars().count();
                char_cursor = end - start;
                byte_cursor = m.end();
                out.push((s, end));
            }
        }
        out
    }

    pub fn current_match(&self) -> Option<(usize, usize)> {
        self.current_idx.and_then(|i| self.matches.get(i).copied())
    }
}

/// Result of a query-replace scan: either a literal rope scan or a request to
/// use the full-text regex snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BufferMatch {
    Literal(Option<(usize, usize)>),
    Snapshot,
}

#[derive(Debug, Clone)]
pub struct QueryReplaceState {
    pub is_regex: bool,
    pub pattern: String,
    pub replacement: String,
    pub current: Option<(usize, usize)>,
    pub replaced_count: usize,
    /// Optional active-region char bounds `(lo, hi)`. `hi` is updated as
    /// replacements change the buffer length.
    pub region: Option<(usize, usize)>,
    regex: Option<Regex>,
}

impl QueryReplaceState {
    pub fn new(is_regex: bool, pattern: String, replacement: String) -> Self {
        let regex = build_regex(&pattern, is_regex);
        Self {
            is_regex,
            pattern,
            replacement,
            current: None,
            replaced_count: 0,
            region: None,
            regex,
        }
    }

    pub fn with_region(mut self, region: Option<(usize, usize)>) -> Self {
        self.region = region;
        self
    }

    pub fn prompt(&self) -> String {
        let mut p = String::new();
        self.write_prompt(&mut p);
        p
    }

    /// Append the prompt to an existing scratch string without allocating.
    pub fn write_prompt(&self, p: &mut String) {
        p.push_str("Query replace ");
        p.push_str(&self.pattern);
        p.push_str(" with ");
        p.push_str(&self.replacement);
        if self.region.is_some() {
            p.push_str(" in region");
        }
        p.push_str(": (y/n/!/./q)");
    }

    /// Literal rope fast path for query-replace matching. Returns
    /// `BufferMatch::Snapshot` when the query needs the regex engine/snapshot
    /// (regexp queries or Unicode smart-case folding on non-ASCII buffers).
    pub fn find_next_on_buffer(
        &mut self,
        buf: &TextBuffer,
        from: usize,
    ) -> BufferMatch {
        if self.is_regex || !self.pattern.is_ascii() {
            return BufferMatch::Snapshot;
        }
        let ci = is_smart_case_insensitive(&self.pattern);
        if ci && !buf.is_ascii() {
            return BufferMatch::Snapshot;
        }
        let effective_from = match self.region {
            Some((lo, _)) => from.max(lo),
            None => from,
        };
        let found = buf
            .find_literal_from(&self.pattern, effective_from, ci)
            .filter(|&(_, e)| self.region.is_none_or(|(_, hi)| e <= hi));
        self.current = found;
        BufferMatch::Literal(found)
    }

    pub fn find_next(&mut self, text: &str, from: usize) -> Option<(usize, usize)> {
        let re = self.regex.as_ref()?;
        let ascii = text.is_ascii();
        let char_len = text_char_len(text);
        let (effective_from, end_char) = match self.region {
            Some((lo, hi)) => (from.max(lo).min(char_len), hi.min(char_len)),
            None => (from.min(char_len), char_len),
        };
        if effective_from > end_char {
            self.current = None;
            return None;
        }
        let from_byte = if ascii {
            effective_from
        } else {
            str_char_to_byte(text, effective_from)
        };
        let end_byte = if ascii {
            end_char
        } else {
            str_char_to_byte(text, end_char)
        };
        let found = re.find(&text[from_byte..end_byte]).map(|m| {
            let abs_start = from_byte + m.start();
            let abs_end = from_byte + m.end();
            if ascii {
                (abs_start, abs_end)
            } else {
                let start_char = effective_from + text[from_byte..abs_start].chars().count();
                let end_char = start_char + text[abs_start..abs_end].chars().count();
                (start_char, end_char)
            }
        });
        self.current = found;
        found
    }

    pub fn expand_replacement(&self, matched: &str) -> String {
        if !self.is_regex {
            return self.replacement.clone();
        }
        if let Some(re) = &self.regex {
            re.replace(matched, self.replacement.as_str()).into_owned()
        } else {
            self.replacement.clone()
        }
    }

    /// Replace every remaining match from `start` to the end of `text` (or to
    /// the active region end when `self.region` is set) in a single pass.
    /// Returns the replacement slice and the number of matches.
    pub fn replace_all_from(&self, text: &str, start: usize) -> Option<(String, usize)> {
        let re = self.regex.as_ref()?;
        let ascii = text.is_ascii();
        let char_len = text_char_len(text);
        let (start_char, end_char) = match self.region {
            Some((lo, hi)) => (start.max(lo).min(char_len), hi.min(char_len)),
            None => (start.min(char_len), char_len),
        };
        let start_char = start_char.min(end_char);
        let start_byte = if ascii {
            start_char
        } else {
            str_char_to_byte(text, start_char)
        };
        let end_byte = if ascii {
            end_char
        } else {
            str_char_to_byte(text, end_char)
        };
        let rest = &text[start_byte..end_byte];
        if self.is_regex {
            let count = re.find_iter(rest).count();
            let replaced = re.replace_all(rest, self.replacement.as_str());
            Some((replaced.into_owned(), count))
        } else {
            let mut out = String::with_capacity(rest.len());
            let mut last = 0usize;
            let mut count = 0usize;
            for m in re.find_iter(rest) {
                out.push_str(&rest[last..m.start()]);
                out.push_str(&self.replacement);
                last = m.end();
                count += 1;
            }
            out.push_str(&rest[last..]);
            Some((out, count))
        }
    }
}

/// Smart case-folding regex builder (case-insensitive unless query contains uppercase).
pub fn build_regex(query: &str, is_regex: bool) -> Option<Regex> {
    let smart_case_insensitive = is_smart_case_insensitive(query);
    let pattern = if is_regex {
        query.to_string()
    } else {
        regex::escape(query)
    };
    RegexBuilder::new(&pattern)
        .case_insensitive(smart_case_insensitive)
        .build()
        .ok()
}