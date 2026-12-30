use std::collections::HashMap;
use std::fs;
use std::path::Path;

use crate::input::{Mods, RawInputEvent, RawKeyCode, TerminalEvent};
use crate::keymap::{Key, KeyStroke, RAW_KEY_MAX};

/// Keyboard layout shift table used when the terminal does not report
/// alternate shifted keys.
#[derive(Debug, Clone)]
pub struct LayoutMap {
    shifted: HashMap<char, char>,
}

impl LayoutMap {
    pub fn us() -> Self {
        let mut shifted = HashMap::new();
        for (base, upper) in [
            ('1', '!'),
            ('2', '@'),
            ('3', '#'),
            ('4', '$'),
            ('5', '%'),
            ('6', '^'),
            ('7', '&'),
            ('8', '*'),
            ('9', '('),
            ('0', ')'),
            ('`', '~'),
            ('-', '_'),
            ('=', '+'),
            ('[', '{'),
            (']', '}'),
            ('\\', '|'),
            (';', ':'),
            ('\'', '"'),
            (',', '<'),
            ('.', '>'),
            ('/', '?'),
        ] {
            shifted.insert(base, upper);
        }
        for c in 'a'..='z' {
            shifted.insert(c, c.to_ascii_uppercase());
        }
        Self { shifted }
    }

    pub fn set(&mut self, base: char, shifted: char) {
        self.shifted.insert(base, shifted);
    }

    /// Resolve `base` under Shift. Characters not present in the table are
    /// assumed to already be the shifted result and pass through unchanged.
    pub fn shift_char(&self, base: char) -> char {
        self.shifted.get(&base).copied().unwrap_or(base)
    }
}

impl Default for LayoutMap {
    fn default() -> Self {
        Self::us()
    }
}

/// Emacs `input-decode-map`-style wire-sequence translation table.
#[derive(Debug, Clone, Default)]
pub struct InputDecodeMap {
    rules: Vec<(Vec<u8>, Vec<KeyStroke>)>,
}

impl InputDecodeMap {
    pub fn add(&mut self, raw: Vec<u8>, replacement: Vec<KeyStroke>) {
        if raw.is_empty() || replacement.is_empty() {
            return;
        }
        self.rules.push((raw, replacement));
    }

    pub fn lookup(&self, raw: &[u8]) -> Option<&[KeyStroke]> {
        self.rules
            .iter()
            .rev()
            .find(|(seq, _)| seq.as_slice() == raw)
            .map(|(_, rep)| rep.as_slice())
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
}

/// Turns wire-level raw key events into canonical Emacs `KeyStroke`s.
#[derive(Debug, Clone)]
pub struct KeyRecognizer {
    pub layout: LayoutMap,
    pub decode_map: InputDecodeMap,
}

impl Default for KeyRecognizer {
    fn default() -> Self {
        Self {
            layout: LayoutMap::us(),
            decode_map: InputDecodeMap::default(),
        }
    }
}

impl KeyRecognizer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_config_str(config: &str) -> Self {
        let mut r = Self::new();
        r.load_config_str(config);
        r
    }

    pub fn from_config_file(path: &Path) -> Self {
        let mut r = Self::new();
        if let Ok(text) = fs::read_to_string(path) {
            r.load_config_str(&text);
        }
        r
    }

    /// Parse user config lines. Invalid lines are ignored.
    ///
    /// - `decode "<escaped terminal bytes>" <emacs key sequence>`
    ///   (legacy terminals without kitty/modifyOtherKeys send `C-?` as
    ///   `0x7f`; use `decode "\x7f" C-?` and, if needed,
    ///   `decode "\x08" <backspace>` to disambiguate Backspace)
    /// - `layout <base-char> <shifted-char>`
    pub fn load_config_str(&mut self, config: &str) {
        for line in config.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let mut parts = trimmed.splitn(2, char::is_whitespace);
            let Some(kind) = parts.next() else {
                continue;
            };
            let rest = parts.next().unwrap_or("").trim();
            match kind {
                "decode" => {
                    let Some((raw_lit, key_seq)) = split_quoted(rest) else {
                        continue;
                    };
                    let Some(raw) = unescape_bytes(raw_lit) else {
                        continue;
                    };
                    let Some(strokes) = parse_emacs_key_sequence(key_seq) else {
                        continue;
                    };
                    self.decode_map.add(raw, strokes);
                }
                "layout" => {
                    let Some((base, rest)) = take_char_token(rest) else {
                        continue;
                    };
                    let Some((shifted, _)) = take_char_token(rest) else {
                        continue;
                    };
                    self.layout.set(base, shifted);
                }
                _ => {}
            }
        }
    }

    pub fn recognize_all(&self, events: Vec<RawInputEvent>) -> Vec<TerminalEvent> {
        let mut out = Vec::new();
        for ev in events {
            out.extend(self.recognize(ev));
        }
        out
    }

    pub fn recognize(&self, event: RawInputEvent) -> Vec<TerminalEvent> {
        match event {
            RawInputEvent::Resize(w, h) => vec![TerminalEvent::Resize(w, h)],
            RawInputEvent::Key(ev) => {
                if let Some(strokes) = self.decode_map.lookup(&ev.raw) {
                    return strokes.iter().map(|&ks| TerminalEvent::Key(ks)).collect();
                }
                match &ev.code {
                    RawKeyCode::Raw(bytes) => raw_strokes(bytes),
                    RawKeyCode::Char {
                        codepoint, shifted, ..
                    } => match self.canonicalize_char(*codepoint, *shifted, ev.mods) {
                        Some(ks) => vec![TerminalEvent::Key(ks)],
                        None => raw_strokes(&ev.raw),
                    },
                    code => {
                        let key = match code {
                            RawKeyCode::Enter => Key::Enter,
                            RawKeyCode::Tab => Key::Tab,
                            RawKeyCode::Backspace => Key::Backspace,
                            RawKeyCode::Esc => Key::Esc,
                            RawKeyCode::Delete => Key::Delete,
                            RawKeyCode::Left => Key::Left,
                            RawKeyCode::Right => Key::Right,
                            RawKeyCode::Up => Key::Up,
                            RawKeyCode::Down => Key::Down,
                            RawKeyCode::Home => Key::Home,
                            RawKeyCode::End => Key::End,
                            RawKeyCode::PageUp => Key::PageUp,
                            RawKeyCode::PageDown => Key::PageDown,
                            RawKeyCode::F(n) => Key::F(*n),
                            RawKeyCode::BackTab => Key::BackTab,
                            RawKeyCode::Raw(_) | RawKeyCode::Char { .. } => unreachable!(),
                        };
                        vec![TerminalEvent::Key(KeyStroke::new(
                            ev.mods.ctrl,
                            ev.mods.meta,
                            ev.mods.shift,
                            key,
                        ))]
                    }
                }
            }
        }
    }

    fn canonicalize_char(
        &self,
        codepoint: u32,
        shifted: Option<u32>,
        mods: Mods,
    ) -> Option<KeyStroke> {
        if codepoint == 0 {
            return Some(KeyStroke::new(
                true,
                mods.meta,
                false,
                Key::Char(' '),
            ));
        }
        let mut ch = if mods.shift {
            match shifted.and_then(char::from_u32) {
                Some(c) => c,
                None => {
                    let base = char::from_u32(codepoint)?;
                    self.layout.shift_char(base)
                }
            }
        } else {
            char::from_u32(codepoint)?
        };

        let ctrl = mods.ctrl;
        let meta = mods.meta;
        if ctrl {
            match ch {
                'm' | 'M' => return Some(KeyStroke::new(false, meta, false, Key::Enter)),
                'i' | 'I' => return Some(KeyStroke::new(false, meta, false, Key::Tab)),
                '[' => return Some(KeyStroke::new(false, meta, false, Key::Esc)),
                '7' => ch = '/',
                '@' => ch = ' ',
                c if c.is_ascii_uppercase() => ch = c.to_ascii_lowercase(),
                _ => {}
            }
        }
        Some(KeyStroke::new(ctrl, meta, false, Key::Char(ch)))
    }
}

fn raw_strokes(bytes: &[u8]) -> Vec<TerminalEvent> {
    bytes
        .chunks(RAW_KEY_MAX)
        .map(|chunk| TerminalEvent::Key(KeyStroke::raw(chunk)))
        .collect()
}

/// Parse an Emacs-style key sequence such as `"C-x C-;"`, `"M-<"`,
/// `"C-M-SPC"`, or `"C-<f1>"`.
pub fn parse_emacs_key_sequence(s: &str) -> Option<Vec<KeyStroke>> {
    let tokens: Vec<&str> = s.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(tokens.len());
    for tok in tokens {
        out.push(parse_key_token(tok)?);
    }
    Some(out)
}

fn parse_key_token(token: &str) -> Option<KeyStroke> {
    let mut rest = token;
    let mut ctrl = false;
    let mut meta = false;
    let mut shift = false;
    loop {
        if let Some(r) = rest.strip_prefix("C-") {
            ctrl = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("M-") {
            meta = true;
            rest = r;
        } else if let Some(r) = rest.strip_prefix("S-") {
            shift = true;
            rest = r;
        } else {
            break;
        }
        if rest.is_empty() {
            return None;
        }
    }

    let code = if rest.starts_with('<') && rest.ends_with('>') && rest.len() >= 3 {
        let inner = &rest[1..rest.len() - 1];
        match inner.to_ascii_lowercase().as_str() {
            "left" => Key::Left,
            "right" => Key::Right,
            "up" => Key::Up,
            "down" => Key::Down,
            "home" => Key::Home,
            "end" => Key::End,
            "prior" | "pageup" => Key::PageUp,
            "next" | "pagedown" => Key::PageDown,
            "delete" => Key::Delete,
            "tab" => Key::Tab,
            "backtab" => Key::BackTab,
            "return" | "enter" => Key::Enter,
            "escape" | "esc" => Key::Esc,
            "space" | "spc" => Key::Char(' '),
            "backspace" | "del" => Key::Backspace,
            other => {
                let n = other.strip_prefix('f')?.parse::<u8>().ok()?;
                if (1..=12).contains(&n) {
                    Key::F(n)
                } else {
                    return None;
                }
            }
        }
    } else {
        match rest {
            "SPC" => Key::Char(' '),
            "RET" => Key::Enter,
            "TAB" => Key::Tab,
            "DEL" => Key::Backspace,
            "ESC" => Key::Esc,
            _ => {
                let mut chars = rest.chars();
                let c = chars.next()?;
                if chars.next().is_some() {
                    return None;
                }
                Key::Char(c)
            }
        }
    };

    let keep_shift = shift && !matches!(code, Key::Char(_));
    Some(KeyStroke::new(ctrl, meta, keep_shift, code))
}

fn split_quoted(s: &str) -> Option<(&str, &str)> {
    let s = s.trim_start();
    if !s.starts_with('"') {
        return None;
    }
    let body = &s[1..];
    let mut escaped = false;
    let mut end = None;
    for (i, ch) in body.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            end = Some(i);
            break;
        }
    }
    let end = end?;
    let inside = &body[..end];
    let rest = body[end + 1..].trim();
    Some((inside, rest))
}

fn take_char_token(s: &str) -> Option<(char, &str)> {
    let s = s.trim_start();
    if s.is_empty() {
        return None;
    }
    if let Some(rest) = s.strip_prefix('"') {
        let mut escaped = false;
        let mut end = None;
        for (i, ch) in rest.char_indices() {
            if escaped {
                escaped = false;
                continue;
            }
            if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                end = Some(i);
                break;
            }
        }
        let end = end?;
        let bytes = unescape_bytes(&rest[..end])?;
        let text = String::from_utf8(bytes).ok()?;
        let mut chars = text.chars();
        let ch = chars.next()?;
        if chars.next().is_some() {
            return None;
        }
        return Some((ch, &rest[end + 1..]));
    }
    let word_end = s.find(char::is_whitespace).unwrap_or(s.len());
    let bytes = unescape_bytes(&s[..word_end])?;
    let text = String::from_utf8(bytes).ok()?;
    let mut chars = text.chars();
    let ch = chars.next()?;
    if chars.next().is_some() {
        return None;
    }
    Some((ch, &s[word_end..]))
}

fn hex_digit(c: char) -> Option<u8> {
    c.to_digit(16).map(|v| v as u8)
}

fn unescape_bytes(s: &str) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            let mut buf = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            continue;
        }
        match chars.next()? {
            'e' => out.push(0x1b),
            'n' => out.push(b'\n'),
            'r' => out.push(b'\r'),
            't' => out.push(b'\t'),
            '0' => out.push(0),
            '\\' => out.push(b'\\'),
            '"' => out.push(b'"'),
            'x' => {
                let h1 = hex_digit(chars.next()?)?;
                let h2 = hex_digit(chars.next()?)?;
                out.push(h1 * 16 + h2);
            }
            'u' => {
                let mut look = chars.clone();
                if look.next() == Some('{') {
                    chars.next();
                    let mut hexs = String::new();
                    while let Some(c) = chars.next() {
                        if c == '}' {
                            break;
                        }
                        hexs.push(c);
                    }
                    let cp = u32::from_str_radix(&hexs, 16).ok()?;
                    let ch = char::from_u32(cp)?;
                    let mut buf = [0u8; 4];
                    out.extend_from_slice(ch.encode_utf8(&mut buf).as_bytes());
                } else {
                    out.push(b'u');
                }
            }
            other => {
                let mut buf = [0u8; 4];
                out.extend_from_slice(other.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    Some(out)
}