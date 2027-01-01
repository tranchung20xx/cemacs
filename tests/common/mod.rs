#![allow(dead_code)]
use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};

/// Insert every character as a literal self-inserting key.
pub fn type_chars(ed: &mut Editor, s: &str) {
    for c in s.chars() {
        ed.handle_key(KeyStroke::char(c));
    }
}

/// Type text, mapping newlines to the Enter key.
pub fn type_str(ed: &mut Editor, s: &str) {
    for c in s.chars() {
        if c == '\n' {
            ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
        } else {
            ed.handle_key(KeyStroke::char(c));
        }
    }
}

/// Alias for `type_chars` kept for tests that type literal characters.
pub fn type_keys(ed: &mut Editor, s: &str) {
    type_chars(ed, s);
}

pub fn press(ed: &mut Editor, key: KeyStroke) {
    ed.handle_key(key);
}
