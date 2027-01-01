use regex::{Regex, RegexBuilder};

use crate::buffer::str_char_to_byte;

/// Emacs smart-case: only treat a query as case-sensitive when it contains an
/// uppercase character.
fn is_smart_case_insensitive(query: &str) -> bool {
    !query.chars().any(char::is_uppercase)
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
        p
    }

    /// True when this search can scan the rope directly without a full
    /// buffer snapshot.
    ///
    /// This fast path is restricted to case-sensitive ASCII literal queries.
    /// For such queries the rope matcher and the regex matcher used by
    /// `recompute` / query-replace are guaranteed to return the same literal
    /// occurrences. All other queries (regex and smart-case insensitive) use
    /// `build_regex` so isearch and query-replace share one Unicode smart-case
    /// folding strategy.
    pub fn can_use_rope_search(&self) -> bool {
        !self.is_regex && self.query.is_ascii() && !is_smart_case_insensitive(&self.query)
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

    pub fn recompute_literal(
        &mut self,
        buf: &crate::buffer::TextBuffer,
        anchor: usize,
        advance_same: bool,
    ) -> Option<usize> {
        if self.query.is_empty() {
            self.reset_recompute();
            return Some(self.origin_point);
        }
        let case_insensitive = is_smart_case_insensitive(&self.query);
        let Some(matches) = buf.find_literal_matches_from(&self.query, 0, case_insensitive) else {
            // Unsupported by the rope fast path (e.g. non-ASCII case folding):
            // fall back to the same regex engine query-replace uses.
            let text = buf.to_string();
            return self.recompute(&text, anchor, advance_same);
        };
        let prev_match = self.reset_recompute();
        self.select_match(matches, prev_match, anchor, advance_same)
    }

    pub fn recompute(&mut self, text: &str, anchor: usize, advance_same: bool) -> Option<usize> {
        let prev_match = self.reset_recompute();
        if self.query.is_empty() {
            return Some(self.origin_point);
        }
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

    pub fn current_match(&self) -> Option<(usize, usize)> {
        self.current_idx.and_then(|i| self.matches.get(i).copied())
    }
}

#[derive(Debug, Clone)]
pub struct QueryReplaceState {
    pub is_regex: bool,
    pub pattern: String,
    pub replacement: String,
    pub current: Option<(usize, usize)>,
    pub replaced_count: usize,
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
            regex,
        }
    }

    pub fn prompt(&self) -> String {
        format!(
            "Query replace {} with {}: (y/n/!/./q)",
            self.pattern, self.replacement
        )
    }

    pub fn find_next(&mut self, text: &str, from: usize) -> Option<(usize, usize)> {
        let re = self.regex.as_ref()?;
        let char_len = text.chars().count();
        let from_char = from.min(char_len);
        let from_byte = str_char_to_byte(text, from_char);
        let found = re.find(&text[from_byte..]).map(|m| {
            let abs_start = from_byte + m.start();
            let abs_end = from_byte + m.end();
            let start_char = from_char + text[from_byte..abs_start].chars().count();
            let end_char = start_char + text[abs_start..abs_end].chars().count();
            (start_char, end_char)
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

    /// Replace every remaining match from `start` to the end of `text` in a
    /// single pass. Returns the replacement suffix and the number of matches.
    pub fn replace_all_from(&self, text: &str, start: usize) -> Option<(String, usize)> {
        let re = self.regex.as_ref()?;
        let char_len = text.chars().count();
        let start = str_char_to_byte(text, start.min(char_len));
        let rest = &text[start..];
        let count = re.find_iter(rest).count();
        if self.is_regex {
            let replaced = re.replace_all(rest, self.replacement.as_str());
            Some((replaced.into_owned(), count))
        } else {
            let mut out = String::with_capacity(rest.len());
            let mut last = 0usize;
            for m in re.find_iter(rest) {
                out.push_str(&rest[last..m.start()]);
                out.push_str(&self.replacement);
                last = m.end();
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