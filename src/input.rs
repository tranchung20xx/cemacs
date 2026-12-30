use crate::keymap::KeyStroke;

/// Final recognized terminal event consumed by the editor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerminalEvent {
    Key(KeyStroke),
    Resize(u16, u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub ctrl: bool,
    pub meta: bool,
    pub shift: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawKeyCode {
    Char {
        codepoint: u32,
        /// Shifted codepoint reported as an alternate key (kitty protocol).
        shifted: Option<u32>,
        /// PC-101 base layout codepoint reported as an alternate key.
        base_layout: Option<u32>,
    },
    Enter,
    Tab,
    Backspace,
    Esc,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    F(u8),
    BackTab,
    /// Unrecognised wire sequence, preserved byte-for-byte.
    Raw(Vec<u8>),
}

/// A key event as reported by the wire protocol, before canonicalization.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawKeyEvent {
    pub code: RawKeyCode,
    pub mods: Mods,
    /// Exact terminal bytes that produced this event.
    pub raw: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawInputEvent {
    Key(RawKeyEvent),
    Resize(u16, u16),
}

/// Terminal-independent wire-protocol parser.
///
/// Feed raw terminal bytes via [`KeyDecoder::feed`], then collect decoded
/// raw events with [`KeyDecoder::drain`]. Canonicalization into `KeyStroke`
/// (keyboard layout, modifier aliases, user decode rules) is done by
/// `KeyRecognizer` in `src/keys.rs`.
#[derive(Debug, Default)]
pub struct KeyDecoder {
    buf: Vec<u8>,
}

impl KeyDecoder {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        self.buf.extend_from_slice(bytes);
    }

    pub fn has_pending(&self) -> bool {
        !self.buf.is_empty()
    }

    pub fn pending(&self) -> &[u8] {
        &self.buf
    }

    pub fn drain(&mut self) -> Vec<RawInputEvent> {
        let mut events = Vec::new();
        let mut i = 0usize;
        let len = self.buf.len();

        while i < len {
            let b = self.buf[i];
            if b == 0x1b {
                match self.parse_escape(i) {
                    Parse::Consumed(n, mut evs) => {
                        i += n;
                        events.append(&mut evs);
                    }
                    Parse::Incomplete => break,
                    Parse::Malformed(n) => {
                        events.push(raw_event(
                            RawKeyCode::Raw(self.buf[i..i + n].to_vec()),
                            Mods::default(),
                            &self.buf[i..i + n],
                        ));
                        i += n;
                    }
                }
                continue;
            }

            if b < 0x20 || b == 0x7f {
                let (code, mods) = control_byte(b);
                events.push(raw_event(code, mods, &[b]));
                i += 1;
                continue;
            }

            let (ch_len, valid_lead) = utf8_len(b);
            if !valid_lead {
                events.push(raw_event(
                    RawKeyCode::Raw(vec![b]),
                    Mods::default(),
                    &[b],
                ));
                i += 1;
                continue;
            }
            if i + ch_len > len {
                break;
            }
            match std::str::from_utf8(&self.buf[i..i + ch_len]) {
                Ok(s) => {
                    if let Some(c) = s.chars().next() {
                        events.push(raw_event(
                            RawKeyCode::Char {
                                codepoint: c as u32,
                                shifted: None,
                                base_layout: None,
                            },
                            Mods::default(),
                            &self.buf[i..i + ch_len],
                        ));
                    } else {
                        events.push(raw_event(
                            RawKeyCode::Raw(self.buf[i..i + ch_len].to_vec()),
                            Mods::default(),
                            &self.buf[i..i + ch_len],
                        ));
                    }
                    i += ch_len;
                }
                Err(_) => {
                    events.push(raw_event(
                        RawKeyCode::Raw(vec![b]),
                        Mods::default(),
                        &[b],
                    ));
                    i += 1;
                }
            }
        }

        if i > 0 {
            self.buf.drain(..i);
        }
        events
    }

    /// Resolve whatever remains after the escape-sequence timeout elapsed.
    pub fn flush_timeout(&mut self) -> Vec<RawInputEvent> {
        let mut events = Vec::new();
        if self.buf.is_empty() {
            return events;
        }
        if self.buf == [0x1b] {
            self.buf.clear();
            events.push(raw_event(
                RawKeyCode::Esc,
                Mods::default(),
                &[0x1b],
            ));
            return events;
        }
        let bytes = std::mem::take(&mut self.buf);
        events.push(raw_event(
            RawKeyCode::Raw(bytes.clone()),
            Mods::default(),
            &bytes,
        ));
        events
    }

    fn parse_escape(&self, start: usize) -> Parse {
        let buf = &self.buf[start..];
        if buf.len() < 2 {
            return Parse::Incomplete;
        }
        match buf[1] {
            b'[' => self.parse_csi(start),
            b'O' => {
                if buf.len() < 3 {
                    return Parse::Incomplete;
                }
                match decode_ss3(buf[2]) {
                    Some(code) => Parse::Consumed(
                        3,
                        vec![raw_event(code, Mods::default(), &buf[..3])],
                    ),
                    None => Parse::Malformed(3),
                }
            }
            // ESC ESC: first is standalone Esc; second decoded next iteration.
            0x1b => Parse::Consumed(
                1,
                vec![raw_event(RawKeyCode::Esc, Mods::default(), &[0x1b])],
            ),
            _ => {
                // ESC + key -> Meta-modified key.
                let b = buf[1];
                if b < 0x20 || b == 0x7f {
                    let (code, mut mods) = control_byte(b);
                    mods.meta = true;
                    return Parse::Consumed(2, vec![raw_event(code, mods, &buf[..2])]);
                }
                let (ch_len, valid) = utf8_len(b);
                if !valid {
                    return Parse::Malformed(2);
                }
                if 1 + ch_len > buf.len() {
                    return Parse::Incomplete;
                }
                match std::str::from_utf8(&buf[1..1 + ch_len]) {
                    Ok(s) => match s.chars().next() {
                        Some(c) => {
                            let n = 1 + ch_len;
                            let code = RawKeyCode::Char {
                                codepoint: c as u32,
                                shifted: None,
                                base_layout: None,
                            };
                            let mods = Mods {
                                meta: true,
                                ..Mods::default()
                            };
                            Parse::Consumed(n, vec![raw_event(code, mods, &buf[..n])])
                        }
                        None => Parse::Malformed(1 + ch_len),
                    },
                    Err(_) => Parse::Malformed(2),
                }
            }
        }
    }

    fn parse_csi(&self, start: usize) -> Parse {
        let buf = &self.buf[start..];
        let mut idx = 2usize;
        while idx < buf.len() && (0x20..=0x3f).contains(&buf[idx]) {
            idx += 1;
        }
        if idx >= buf.len() {
            if buf.len() > 64 {
                return Parse::Malformed(buf.len());
            }
            return Parse::Incomplete;
        }
        if !(0x40..=0x7e).contains(&buf[idx]) {
            return Parse::Malformed(1);
        }
        let seq_len = idx + 1;
        let params = &buf[2..idx];
        let final_byte = buf[idx];
        match decode_csi(params, final_byte) {
            Some((code, mods)) => {
                Parse::Consumed(seq_len, vec![raw_event(code, mods, &buf[..seq_len])])
            }
            None => Parse::Malformed(seq_len),
        }
    }
}

fn raw_event(code: RawKeyCode, mods: Mods, bytes: &[u8]) -> RawInputEvent {
    RawInputEvent::Key(RawKeyEvent {
        code,
        mods,
        raw: bytes.to_vec(),
    })
}

enum Parse {
    Consumed(usize, Vec<RawInputEvent>),
    Incomplete,
    Malformed(usize),
}

/// Returns `(utf8 byte length, valid leading byte)`.
fn utf8_len(b: u8) -> (usize, bool) {
    if b < 0x80 {
        (1, true)
    } else if (0xc2..=0xdf).contains(&b) {
        (2, true)
    } else if (0xe0..=0xef).contains(&b) {
        (3, true)
    } else if (0xf0..=0xf4).contains(&b) {
        (4, true)
    } else {
        (1, false)
    }
}

fn control_byte(b: u8) -> (RawKeyCode, Mods) {
    let ctrl = |c: char| {
        (
            RawKeyCode::Char {
                codepoint: c as u32,
                shifted: None,
                base_layout: None,
            },
            Mods {
                ctrl: true,
                ..Mods::default()
            },
        )
    };
    match b {
        0x00 => ctrl(' '),
        0x09 => (RawKeyCode::Tab, Mods::default()),
        0x0d => (RawKeyCode::Enter, Mods::default()),
        0x1c => ctrl('\\'),
        0x1d => ctrl(']'),
        0x1e => ctrl('^'),
        0x1f => ctrl('_'),
        0x7f => (RawKeyCode::Backspace, Mods::default()),
        0x01..=0x1a => ctrl((b'a' + b - 1) as char),
        _ => (RawKeyCode::Raw(vec![b]), Mods::default()),
    }
}

/// Decode xterm/kitty modifier parameter (1 = none, add 1 for each modifier bit).
fn decode_modifier(param: Option<&str>) -> Mods {
    let v: u32 = param
        .and_then(|p| p.split(':').next())
        .and_then(|p| p.parse().ok())
        .unwrap_or(1);
    let bits = v.saturating_sub(1);
    Mods {
        shift: bits & 1 != 0,
        meta: bits & 2 != 0,
        ctrl: bits & 4 != 0,
    }
}

fn parse_params(params: &[u8]) -> Vec<&str> {
    std::str::from_utf8(params)
        .unwrap_or("")
        .split(';')
        .collect()
}

fn param_num(s: &str) -> Option<u32> {
    s.split(':').next()?.parse().ok()
}

fn codepoint_code(
    cp: u32,
    shifted: Option<u32>,
    base_layout: Option<u32>,
) -> Option<RawKeyCode> {
    match cp {
        8 | 127 => Some(RawKeyCode::Backspace),
        9 => Some(RawKeyCode::Tab),
        13 => Some(RawKeyCode::Enter),
        27 => Some(RawKeyCode::Esc),
        0 => Some(RawKeyCode::Char {
            codepoint: 0,
            shifted,
            base_layout,
        }),
        c if c >= 32 => Some(RawKeyCode::Char {
            codepoint: c,
            shifted,
            base_layout,
        }),
        _ => None,
    }
}

fn decode_csi(params: &[u8], final_byte: u8) -> Option<(RawKeyCode, Mods)> {
    let parts = parse_params(params);

    if final_byte == b'u' {
        // kitty keyboard protocol:
        // CSI codepoint[:shifted[:base_layout]] ; modifiers[:event_type] u
        let first = parts.first().copied().unwrap_or("");
        let mut fields = first.split(':');
        let cp: u32 = fields.next()?.parse().ok()?;
        let shifted = fields.next().and_then(|s| s.parse().ok());
        let base_layout = fields.next().and_then(|s| s.parse().ok());
        let mods = decode_modifier(parts.get(1).copied());
        let code = codepoint_code(cp, shifted, base_layout)?;
        return Some((code, mods));
    }

    if final_byte == b'~' {
        // xterm modifyOtherKeys: CSI 27 ; modifiers ; codepoint ~
        if parts.len() >= 3 && parts[0] == "27" {
            let mods = decode_modifier(Some(parts[1]));
            let cp: u32 = param_num(parts[2])?;
            let code = codepoint_code(cp, None, None)?;
            return Some((code, mods));
        }
        let num = param_num(parts.first().copied().unwrap_or(""))?;
        let mods = decode_modifier(parts.get(1).copied());
        let code = match num {
            1 | 7 => RawKeyCode::Home,
            3 => RawKeyCode::Delete,
            4 | 8 => RawKeyCode::End,
            5 => RawKeyCode::PageUp,
            6 => RawKeyCode::PageDown,
            11 => RawKeyCode::F(1),
            12 => RawKeyCode::F(2),
            13 => RawKeyCode::F(3),
            14 => RawKeyCode::F(4),
            15 => RawKeyCode::F(5),
            17 => RawKeyCode::F(6),
            18 => RawKeyCode::F(7),
            19 => RawKeyCode::F(8),
            20 => RawKeyCode::F(9),
            21 => RawKeyCode::F(10),
            23 => RawKeyCode::F(11),
            24 => RawKeyCode::F(12),
            _ => return None,
        };
        return Some((code, mods));
    }

    let mods = decode_modifier(parts.get(1).copied());
    let code = match final_byte {
        b'A' => RawKeyCode::Up,
        b'B' => RawKeyCode::Down,
        b'C' => RawKeyCode::Right,
        b'D' => RawKeyCode::Left,
        b'H' => RawKeyCode::Home,
        b'F' => RawKeyCode::End,
        b'P' => RawKeyCode::F(1),
        b'Q' => RawKeyCode::F(2),
        b'R' => RawKeyCode::F(3),
        b'S' => RawKeyCode::F(4),
        b'Z' => {
            let mut m = mods;
            m.shift = true;
            return Some((RawKeyCode::BackTab, m));
        }
        _ => return None,
    };
    Some((code, mods))
}

fn decode_ss3(byte: u8) -> Option<RawKeyCode> {
    let code = match byte {
        b'A' => RawKeyCode::Up,
        b'B' => RawKeyCode::Down,
        b'C' => RawKeyCode::Right,
        b'D' => RawKeyCode::Left,
        b'H' => RawKeyCode::Home,
        b'F' => RawKeyCode::End,
        b'P' => RawKeyCode::F(1),
        b'Q' => RawKeyCode::F(2),
        b'R' => RawKeyCode::F(3),
        b'S' => RawKeyCode::F(4),
        _ => return None,
    };
    Some(code)
}