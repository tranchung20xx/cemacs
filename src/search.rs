use regex::{Regex, RegexBuilder};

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

    pub fn recompute(&mut self, text: &str, anchor: usize, advance_same: bool) -> Option<usize> {
        let prev_match = self.current_match();
        self.matches.clear();
        self.current_idx = None;
        self.wrapped = false;
        self.failing = false;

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
        let new_matches: Vec<(usize, usize)> = {
            let Some(re) = self.compiled.as_ref().and_then(|c| c.regex.as_ref()) else {
                self.failing = true;
                return None;
            };
            re.find_iter(text)
                .filter(|m| m.start() != m.end())
                .map(|m| (m.start(), m.end()))
                .collect()
        };
        self.matches = new_matches;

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
        let mut from = from.min(text.len());
        while from > 0 && !text.is_char_boundary(from) {
            from -= 1;
        }
        let found = re
            .find(&text[from..])
            .map(|m| (from + m.start(), from + m.end()));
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
        let mut start = start.min(text.len());
        while start > 0 && !text.is_char_boundary(start) {
            start -= 1;
        }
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
    let smart_case_insensitive = !query.chars().any(|c| c.is_uppercase());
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