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

#[derive(Debug, Clone, PartialEq, Eq, Default)]
enum PendingEscape {
    #[default]
    None,
    Esc,
    Csi(Vec<u8>),
    Osc,
    OscEsc,
}

/// Stateful ANSI parser that carries both active SGR style and incomplete
/// escape sequences across output lines.
#[derive(Debug, Clone, Default)]
pub struct AnsiParser {
    style: AnsiStyle,
    pending: PendingEscape,
}

impl AnsiParser {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn style(&self) -> AnsiStyle {
        self.style
    }

    /// Parse one line, carrying style and unfinished escape sequences to the
    /// next call.
    pub fn parse_line(&mut self, input: &str) -> (String, Vec<AnsiSpan>) {
        parse_ansi_line_state(input, self)
    }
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

fn parse_sgr_groups(params: &str) -> Vec<Vec<u16>> {
    if params.is_empty() {
        return Vec::new();
    }
    params
        .split(';')
        .map(|group| {
            group
                .split(':')
                .map(|part| {
                    if part.is_empty() {
                        0
                    } else {
                        part.parse::<u16>().unwrap_or(0)
                    }
                })
                .collect()
        })
        .collect()
}

fn set_color(style: &mut AnsiStyle, target: u16, color: Color) {
    if target == 38 {
        style.fg = Some(color);
    } else {
        style.bg = Some(color);
    }
}

/// Parse colon-form extended color parameters such as `38:5:196`,
/// `38:2:r:g:b`, or `38:2:colorspace:r:g:b` (an empty colorspace yields
/// `38:2::r:g:b`).
fn parse_colon_color(group: &[u16]) -> Option<Color> {
    match *group.get(1)? {
        5 => {
            let idx = u8::try_from(*group.get(2)?).ok()?;
            Some(ansi256(idx))
        }
        2 => {
            let (r, g, b) = if group.len() >= 6 {
                (
                    u8::try_from(*group.get(3)?).ok()?,
                    u8::try_from(*group.get(4)?).ok()?,
                    u8::try_from(*group.get(5)?).ok()?,
                )
            } else if group.len() >= 5 {
                (
                    u8::try_from(*group.get(2)?).ok()?,
                    u8::try_from(*group.get(3)?).ok()?,
                    u8::try_from(*group.get(4)?).ok()?,
                )
            } else {
                return None;
            };
            Some(Color::rgb(r, g, b))
        }
        _ => None,
    }
}

fn parse_semicolon_color(groups: &[Vec<u16>], start: usize) -> Option<(Color, usize)> {
    let mode_group = groups.get(start)?;
    if mode_group.len() != 1 {
        return None;
    }
    match mode_group[0] {
        5 => {
            let idx_group = groups.get(start + 1)?;
            if idx_group.len() != 1 {
                return None;
            }
            let idx = u8::try_from(idx_group[0]).ok()?;
            Some((ansi256(idx), 2))
        }
        2 => {
            let r_group = groups.get(start + 1)?;
            let g_group = groups.get(start + 2)?;
            let b_group = groups.get(start + 3)?;
            if r_group.len() != 1 || g_group.len() != 1 || b_group.len() != 1 {
                return None;
            }
            let r = u8::try_from(r_group[0]).ok()?;
            let g = u8::try_from(g_group[0]).ok()?;
            let b = u8::try_from(b_group[0]).ok()?;
            Some((Color::rgb(r, g, b), 4))
        }
        _ => None,
    }
}

fn apply_sgr(style: &mut AnsiStyle, groups: &[Vec<u16>]) {
    if groups.is_empty() {
        *style = AnsiStyle::default();
        return;
    }
    let mut i = 0usize;
    while i < groups.len() {
        let group = &groups[i];
        if group.is_empty() {
            i += 1;
            continue;
        }
        if group.len() > 1 {
            let p = group[0];
            match p {
                0 => *style = AnsiStyle::default(),
                1 => style.bold = true,
                22 => style.bold = false,
                4 => style.underline = group.get(1).is_none_or(|&v| v != 0),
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
                    if let Some(color) = parse_colon_color(group) {
                        set_color(style, p, color);
                    }
                }
                _ => {}
            }
            i += 1;
            continue;
        }
        let p = group[0];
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
                if let Some((color, consumed)) = parse_semicolon_color(groups, i + 1) {
                    set_color(style, p, color);
                    i += 1 + consumed;
                    continue;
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

fn parse_ansi_line_state(input: &str, parser: &mut AnsiParser) -> (String, Vec<AnsiSpan>) {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut spans = Vec::new();
    let mut current = parser.style;
    let mut seg_start = 0usize;
    let mut i = 0usize;

    let flush = |out_len: usize, spans: &mut Vec<AnsiSpan>, seg_start: &mut usize, style: AnsiStyle| {
        push_span(spans, *seg_start, out_len, style);
        *seg_start = out_len;
    };

    while i < bytes.len() {
        let pending = std::mem::take(&mut parser.pending);
        match pending {
            PendingEscape::None => {
                if bytes[i] == 0x1b {
                    parser.pending = PendingEscape::Esc;
                    i += 1;
                } else {
                    let ch = match input[i..].chars().next() {
                        Some(c) => c,
                        None => break,
                    };
                    out.push(ch);
                    i += ch.len_utf8();
                }
            }
            PendingEscape::Esc => match bytes[i] {
                b'[' => {
                    parser.pending = PendingEscape::Csi(Vec::new());
                    i += 1;
                }
                b']' => {
                    parser.pending = PendingEscape::Osc;
                    i += 1;
                }
                0x1b => {
                    parser.pending = PendingEscape::Esc;
                    i += 1;
                }
                _ => {
                    // Two-byte escape (charset, etc.): strip both bytes.
                    i += 1;
                }
            },
            PendingEscape::Csi(mut buf) => {
                let b = bytes[i];
                if (0x40..=0x7e).contains(&b) {
                    if b == b'm' {
                        let params_str = String::from_utf8_lossy(&buf);
                        let groups = parse_sgr_groups(&params_str);
                        let before = current;
                        apply_sgr(&mut current, &groups);
                        if current != before {
                            flush(out.len(), &mut spans, &mut seg_start, before);
                        }
                    }
                    i += 1;
                } else if b == 0x1b {
                    parser.pending = PendingEscape::Esc;
                    i += 1;
                } else if buf.len() < 4096 {
                    buf.push(b);
                    parser.pending = PendingEscape::Csi(buf);
                    i += 1;
                } else {
                    // Drop absurdly long unterminated CSI instead of growing
                    // memory without bound.
                    i += 1;
                }
            }
            PendingEscape::Osc => {
                let b = bytes[i];
                if b == 0x07 {
                    // Terminated by BEL.
                } else if b == 0x1b {
                    parser.pending = PendingEscape::OscEsc;
                } else {
                    parser.pending = PendingEscape::Osc;
                }
                i += 1;
            }
            PendingEscape::OscEsc => {
                let b = bytes[i];
                if b == b'\\' || b == 0x07 {
                    // Terminated by ST (ESC \) or BEL.
                } else if b == 0x1b {
                    parser.pending = PendingEscape::OscEsc;
                } else {
                    parser.pending = PendingEscape::Osc;
                }
                i += 1;
            }
        }
    }

    flush(out.len(), &mut spans, &mut seg_start, current);
    for span in &mut spans {
        span.start = crate::buffer::str_byte_to_char(&out, span.start);
        span.end = crate::buffer::str_byte_to_char(&out, span.end);
    }
    parser.style = current;
    (out, spans)
}

/// Parse one output line, stripping ANSI escape sequences and returning the
/// clean text plus styled char spans relative to that clean text. `state`
/// carries the active SGR style across lines.
///
/// This convenience wrapper does not carry incomplete escape sequences across
/// calls; use [`AnsiParser::parse_line`] for streaming compiler output where a
/// CSI or OSC sequence may span lines.
pub fn parse_ansi_line(input: &str, state: &mut AnsiStyle) -> (String, Vec<AnsiSpan>) {
    let mut parser = AnsiParser {
        style: *state,
        pending: PendingEscape::None,
    };
    let result = parser.parse_line(input);
    *state = parser.style;
    result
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
    fn parses_colon_form_sgr_colors() {
        let mut state = AnsiStyle::default();
        let (text, spans) = parse_ansi_line(
            "\x1b[38:5:196mX\x1b[48:2::1:2:3mY\x1b[38:2:4:5:6mZ\x1b[0m",
            &mut state,
        );
        assert_eq!(text, "XYZ");
        assert_eq!(spans.len(), 3);
        assert_eq!(spans[0].style.fg, Some(Color::rgb(255, 0, 0)));
        assert_eq!(spans[1].style.fg, Some(Color::rgb(255, 0, 0)));
        assert_eq!(spans[1].style.bg, Some(Color::rgb(1, 2, 3)));
        assert_eq!(spans[2].style.fg, Some(Color::rgb(4, 5, 6)));
        assert!(state.is_default());
    }

    #[test]
    fn parser_carries_multiline_escapes_and_csi() {
        let mut parser = AnsiParser::new();
        let (text, spans) = parser.parse_line("\x1b]0;multi");
        assert_eq!(text, "");
        assert!(spans.is_empty());
        let (text, spans) = parser.parse_line("line title\x07after");
        assert_eq!(text, "after");
        assert!(spans.is_empty());

        let (text, _) = parser.parse_line("a\x1b[31");
        assert_eq!(text, "a");
        let (text, spans) = parser.parse_line("mred\x1b[0m");
        assert_eq!(text, "red");
        assert_eq!(spans.len(), 1);
        assert_eq!(spans[0].style.fg, Some(ansi16(1)));
        assert!(parser.style().is_default());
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
