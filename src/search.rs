use regex::{Regex, RegexBuilder};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchDir {
    Forward,
    Backward,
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

        let Some(re) = build_regex(&self.query, self.is_regex) else {
            self.failing = true;
            return None;
        };

        for m in re.find_iter(text) {
            if m.start() != m.end() {
                self.matches.push((m.start(), m.end()));
            }
        }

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
}

impl QueryReplaceState {
    pub fn new(is_regex: bool, pattern: String, replacement: String) -> Self {
        Self {
            is_regex,
            pattern,
            replacement,
            current: None,
            replaced_count: 0,
        }
    }

    pub fn prompt(&self) -> String {
        format!(
            "Query replace {} with {}: (y/n/!/./q)",
            self.pattern, self.replacement
        )
    }

    pub fn find_next(&mut self, text: &str, from: usize) -> Option<(usize, usize)> {
        let re = build_regex(&self.pattern, self.is_regex)?;
        let mut from = from.min(text.len());
        while from > 0 && !text.is_char_boundary(from) {
            from -= 1;
        }
        let found = re.find(&text[from..]).map(|m| (from + m.start(), from + m.end()));
        self.current = found;
        found
    }

    pub fn expand_replacement(&self, matched: &str) -> String {
        if !self.is_regex {
            return self.replacement.clone();
        }
        if let Some(re) = build_regex(&self.pattern, true) {
            re.replace(matched, self.replacement.as_str()).into_owned()
        } else {
            self.replacement.clone()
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