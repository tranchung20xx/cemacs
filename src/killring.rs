/// GNU Emacs-style kill ring with consecutive append/prepend support.
#[derive(Debug, Clone)]
pub struct KillRing {
    entries: Vec<String>,
    max_len: usize,
    yank_index: usize,
}

impl Default for KillRing {
    fn default() -> Self {
        Self::new(60)
    }
}

impl KillRing {
    pub fn new(max_len: usize) -> Self {
        Self {
            entries: Vec::new(),
            max_len: max_len.max(1),
            yank_index: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Push killed text onto the ring.
    /// - If `append` is true and the ring is non-empty, appends to the newest entry.
    /// - Else if `prepend` is true and the ring is non-empty, prepends to the newest entry.
    /// - Otherwise inserts a new entry at the front (evicting oldest if over `max_len`).
    pub fn push(&mut self, text: impl Into<String>, append: bool, prepend: bool) {
        let text = text.into();
        if text.is_empty() {
            return;
        }
        if append && let Some(top) = self.entries.last_mut() {
            top.push_str(&text);
            self.yank_index = self.entries.len() - 1;
            return;
        }
        if prepend && let Some(top) = self.entries.last_mut() {
            top.insert_str(0, &text);
            self.yank_index = self.entries.len() - 1;
            return;
        }
        if self.entries.len() >= self.max_len {
            self.entries.remove(0);
        }
        self.entries.push(text);
        self.yank_index = self.entries.len() - 1;
    }

    /// Return the most recently killed entry and reset `yank_index` to it.
    pub fn yank(&mut self) -> Option<&str> {
        if self.entries.is_empty() {
            return None;
        }
        self.yank_index = self.entries.len() - 1;
        self.entries.get(self.yank_index).map(String::as_str)
    }

    /// Cycle backward through the kill ring (wrapping around).
    pub fn yank_pop(&mut self) -> Option<&str> {
        if self.entries.is_empty() {
            return None;
        }
        if self.yank_index == 0 {
            self.yank_index = self.entries.len() - 1;
        } else {
            self.yank_index -= 1;
        }
        self.entries.get(self.yank_index).map(String::as_str)
    }

    pub fn current(&self) -> Option<&str> {
        self.entries.get(self.yank_index).map(String::as_str)
    }

    /// Return all kill-ring entries from newest to oldest.
    pub fn all_entries(&self) -> Vec<String> {
        self.entries.iter().rev().cloned().collect()
    }

    /// Point `yank_index` at the newest entry matching `text`, if present.
    pub fn select_entry(&mut self, text: &str) {
        if let Some(idx) = self.entries.iter().rposition(|e| e == text) {
            self.yank_index = idx;
        }
    }
}