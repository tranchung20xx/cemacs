use crate::display::Color;

/// Active ANSI SGR style. `None` colors mean the terminal default/theme
/// foreground/background.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AnsiStyle {
    pub fg: Option<Color>,
    pub bg: Option<Color>,
    pub bold: bool,
    pub underline: bool,
    pub reverse: bool,
}

impl AnsiStyle {
    pub fn is_default(&self) -> bool {
        self.fg.is_none() && self.bg.is_none() && !self.bold && !self.underline && !self.reverse
    }
}

/// A run of styled text within the cleaned (escape-free) line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnsiSpan {
    pub start: usize,
    pub end: usize,
    pub style: AnsiStyle,
}

const ANSI16: [(u8, u8, u8); 16] = [
    (0x00, 0x00, 0x00),
    (0xcd, 0x00, 0x00),
    (0x00, 0xcd, 0x00),
    (0xcd, 0xcd, 0x00),
    (0x00, 0x00, 0xee),
    (0xcd, 0x00, 0xcd),
    (0x00, 0xcd, 0xcd),
    (0xe5, 0xe5, 0xe5),
    (0x7f, 0x7f, 0x7f),
    (0xff, 0x00, 0x00),
    (0x00, 0xff, 0x00),
    (0xff, 0xff, 0x00),
    (0x5c, 0x5c, 0xff),
    (0xff, 0x00, 0xff),
    (0x00, 0xff, 0xff),
    (0xff, 0xff, 0xff),
];

fn ansi16(index: u8) -> Color {
    let (r, g, b) = ANSI16[index as usize % 16];
    Color::rgb(r, g, b)
}

fn ansi256(index: u8) -> Color {
    match index {
        0..=15 => ansi16(index),
        16..=231 => {
            let n = index - 16;
            const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
            let r = LEVELS[(n / 36) as usize];
            let g = LEVELS[((n % 36) / 6) as usize];
            let b = LEVELS[(n % 6) as usize];
            Color::rgb(r, g, b)
        }
        232..=255 => {
            let v = 8u8.saturating_add(10 * (index - 232));
            Color::rgb(v, v, v)
        }
    }
}

fn parse_extended(params: &[u16]) -> Option<(Color, usize)> {
    match params.first().copied()? {
        5 => {
            let idx = *params.get(1)?;
            let idx = u8::try_from(idx).ok()?;
            Some((ansi256(idx), 2))
        }
        2 => {
            let r = u8::try_from(*params.get(1)?).ok()?;
            let g = u8::try_from(*params.get(2)?).ok()?;
            let b = u8::try_from(*params.get(3)?).ok()?;
            Some((Color::rgb(r, g, b), 4))
        }
        _ => None,
    }
}

fn apply_sgr(style: &mut AnsiStyle, params: &[u16]) {
    if params.is_empty() {
        *style = AnsiStyle::default();
        return;
    }
    let mut i = 0usize;
    while i < params.len() {
        let p = params[i];
        match p {
            0 => *style = AnsiStyle::default(),
            1 => style.bold = true,
            22 => style.bold = false,
            4 => style.underline = true,
            24 => style.underline = false,
            7 => style.reverse = true,
            27 => style.reverse = false,
            30..=37 => style.fg = Some(ansi16((p - 30) as u8)),
            39 => style.fg = None,
            40..=47 => style.bg = Some(ansi16((p - 40) as u8)),
            49 => style.bg = None,
            90..=97 => style.fg = Some(ansi16((p - 90 + 8) as u8)),
            100..=107 => style.bg = Some(ansi16((p - 100 + 8) as u8)),
            38 | 48 => {
                if let Some((color, consumed)) = parse_extended(&params[i + 1..]) {
                    if p == 38 {
                        style.fg = Some(color);
                    } else {
                        style.bg = Some(color);
                    }
                    i += consumed;
                }
            }
            _ => {}
        }
        i += 1;
    }
}

fn push_span(spans: &mut Vec<AnsiSpan>, start: usize, end: usize, style: AnsiStyle) {
    if start >= end || style.is_default() {
        return;
    }
    if let Some(last) = spans.last_mut()
        && last.end == start
        && last.style == style
    {
        last.end = end;
        return;
    }
    spans.push(AnsiSpan { start, end, style });
}

/// Parse one output line, stripping ANSI escape sequences and returning the
/// clean text plus styled char spans relative to that clean text. `state`
/// carries the active SGR style across lines.
pub fn parse_ansi_line(input: &str, state: &mut AnsiStyle) -> (String, Vec<AnsiSpan>) {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut spans = Vec::new();
    let mut current = *state;
    let mut seg_start = 0usize;
    let mut i = 0usize;

    let flush = |out_len: usize, spans: &mut Vec<AnsiSpan>, seg_start: &mut usize, style: AnsiStyle| {
        push_span(spans, *seg_start, out_len, style);
        *seg_start = out_len;
    };

    while i < bytes.len() {
        if bytes[i] == 0x1b {
            if i + 1 >= bytes.len() {
                // Truncated lone ESC: strip it.
                i += 1;
                continue;
            }
            match bytes[i + 1] {
                b'[' => {
                    // CSI: params/intermediates until final byte 0x40..=0x7e.
                    let mut j = i + 2;
                    while j < bytes.len() && !(0x40..=0x7e).contains(&bytes[j]) {
                        j += 1;
                    }
                    if j >= bytes.len() {
                        // Unterminated CSI: strip the rest of the line.
                        break;
                    }
                    let final_byte = bytes[j];
                    if final_byte == b'm' {
                        let params_str = &input[i + 2..j];
                        let params: Vec<u16> = if params_str.is_empty() {
                            Vec::new()
                        } else {
                            params_str
                                .split(';')
                                .map(|part| part.split(':').next().unwrap_or("").parse::<u16>().ok())
                                .collect::<Vec<_>>()
                                .into_iter()
                                .map(|p| p.unwrap_or(0))
                                .collect()
                        };
                        let before = current;
                        apply_sgr(&mut current, &params);
                        if current != before {
                            flush(out.len(), &mut spans, &mut seg_start, before);
                        }
                    }
                    i = j + 1;
                }
                b']' => {
                    // OSC: terminated by BEL or ST (ESC \).
                    let mut j = i + 2;
                    while j < bytes.len() {
                        if bytes[j] == 0x07 {
                            j += 1;
                            break;
                        }
                        if bytes[j] == 0x1b && j + 1 < bytes.len() && bytes[j + 1] == b'\\' {
                            j += 2;
                            break;
                        }
                        j += 1;
                    }
                    i = j;
                }
                _ => {
                    // Two-byte escape (charset, etc.): strip.
                    i += 2;
                }
            }
            continue;
        }
        let ch = match input[i..].chars().next() {
            Some(c) => c,
            None => break,
        };
        out.push(ch);
        i += ch.len_utf8();
    }

    flush(out.len(), &mut spans, &mut seg_start, current);
    for span in &mut spans {
        span.start = crate::buffer::str_byte_to_char(&out, span.start);
        span.end = crate::buffer::str_byte_to_char(&out, span.end);
    }
    *state = current;
    (out, spans)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_sgr_and_tracks_basic_styles() {
        let mut state = AnsiStyle::default();
        let (text, spans) = parse_ansi_line("\x1b[31mred\x1b[0m plain", &mut state);
        assert_eq!(text, "red plain");
        assert_eq!(spans.len(), 1);
        assert_eq!((spans[0].start, spans[0].end), (0, 3));
        assert_eq!(spans[0].style.fg, Some(ansi16(1)));
        assert!(state.is_default());

        let (text, spans) = parse_ansi_line("\x1b[1;4;7mhi\x1b[22;24;27mx", &mut state);
        assert_eq!(text, "hix");
        assert_eq!(spans.len(), 1);
        assert!(spans[0].style.bold && spans[0].style.underline && spans[0].style.reverse);
        assert!(state.is_default());
    }

    #[test]
    fn handles_extended_colors_and_state_across_lines() {
        let mut state = AnsiStyle::default();
        let (text, spans) = parse_ansi_line("\x1b[38;5;196mX\x1b[48;2;1;2;3mY", &mut state);
        assert_eq!(text, "XY");
        assert_eq!(spans.len(), 2);
        assert_eq!(spans[0].style.fg, Some(Color::rgb(255, 0, 0)));
        assert_eq!(spans[1].style.fg, Some(Color::rgb(255, 0, 0)));
        assert_eq!(spans[1].style.bg, Some(Color::rgb(1, 2, 3)));
        assert_eq!(state.fg, Some(Color::rgb(255, 0, 0)));
        assert_eq!(state.bg, Some(Color::rgb(1, 2, 3)));

        // Carry style into the next line until reset; 39/49 reset colors.
        let (text, spans) = parse_ansi_line("next\x1b[39;49m plain", &mut state);
        assert_eq!(text, "next plain");
        assert_eq!(spans.len(), 1);
        assert_eq!((spans[0].start, spans[0].end), (0, 4));
        assert_eq!(spans[0].style.fg, Some(Color::rgb(255, 0, 0)));
        assert_eq!(spans[0].style.bg, Some(Color::rgb(1, 2, 3)));
        assert!(state.fg.is_none() && state.bg.is_none());
    }

    #[test]
    fn grayscale_256_and_invalid_params() {
        assert_eq!(ansi256(232), Color::rgb(8, 8, 8));
        assert_eq!(ansi256(255), Color::rgb(238, 238, 238));
        let mut state = AnsiStyle::default();
        let (text, spans) = parse_ansi_line("\x1b[399ma\x1b[38;5;999mb", &mut state);
        assert_eq!(text, "ab");
        assert!(spans.is_empty());
    }

    #[test]
    fn strips_non_sgr_csi_osc_and_truncated_escapes() {
        let mut state = AnsiStyle::default();
        let (text, spans) = parse_ansi_line("\x1b[2Kabc\x1b]0;title\x07def\x1b", &mut state);
        assert_eq!(text, "abcdef");
        assert!(spans.is_empty());
        let (text, _) = parse_ansi_line("x\x1b[31", &mut state);
        assert_eq!(text, "x");
    }
}
