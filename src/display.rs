use std::fmt::Write as _;

use unicode_width::UnicodeWidthChar;

use crate::ansi::AnsiSpan;
use crate::compile::ErrorKind;
use crate::editor::Editor;
use crate::layout::{self, RowSpan};
use crate::modes::{ModeId, Theme, TokenKind};
use crate::window::{Divider, Window, WindowId};

/// Terminal-independent color model. Backends translate this into their own
/// escape sequences or attributes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Color {
    Rgb { r: u8, g: u8, b: u8 },
    Reset,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self::Rgb { r, g, b }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    /// Visual column width (0 = continuation cell of a wide char, 1 = normal, 2 = wide).
    pub width: u8,
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub reverse: bool,
    pub underline: bool,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            ch: ' ',
            width: 1,
            fg: Color::rgb(0xff, 0xff, 0xff),
            bg: Color::rgb(0x00, 0x00, 0x00),
            bold: false,
            reverse: false,
            underline: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Style {
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub underline: bool,
}

impl Style {
    fn plain(fg: Color, bg: Color) -> Self {
        Self {
            fg,
            bg,
            bold: false,
            underline: false,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Viewport {
    x: u16,
    w: u16,
    hscroll: u16,
}

#[derive(Debug, Clone)]
pub struct ScreenBuf {
    pub width: u16,
    pub height: u16,
    cells: Vec<Cell>,
}

impl ScreenBuf {
    pub fn new(width: u16, height: u16, fg: Color, bg: Color) -> Self {
        let count = width as usize * height as usize;
        Self {
            width,
            height,
            cells: vec![
                Cell {
                    ch: ' ',
                    width: 1,
                    fg,
                    bg,
                    bold: false,
                    reverse: false,
                    underline: false,
                };
                count
            ],
        }
    }

    pub fn clear(&mut self, fg: Color, bg: Color) {
        let blank = Cell {
            ch: ' ',
            width: 1,
            fg,
            bg,
            bold: false,
            reverse: false,
            underline: false,
        };
        let count = self.width as usize * self.height as usize;
        if self.cells.len() != count {
            self.cells = vec![blank; count];
        } else {
            self.cells.fill(blank);
        }
    }

    #[inline]
    pub fn set(&mut self, x: u16, y: u16, cell: Cell) {
        if x < self.width && y < self.height {
            let idx = y as usize * self.width as usize + x as usize;
            self.cells[idx] = cell;
        }
    }

    /// Fill a horizontal run with `ch` and `style`, clipping to screen bounds.
    pub fn fill_row_char(
        &mut self,
        x: u16,
        y: u16,
        width: u16,
        ch: char,
        style: Style,
    ) {
        if y >= self.height || width == 0 {
            return;
        }
        let Style {
            fg,
            bg,
            bold,
            underline,
        } = style;
        let cell = Cell {
            ch,
            width: 1,
            fg,
            bg,
            bold,
            reverse: false,
            underline,
        };
        let start = x.min(self.width) as usize;
        let end = x.saturating_add(width).min(self.width) as usize;
        let row = y as usize * self.width as usize;
        for col in start..end {
            self.cells[row + col] = cell;
        }
    }

    #[inline]
    pub fn get(&self, x: u16, y: u16) -> &Cell {
        let idx = y as usize * self.width as usize + x as usize;
        &self.cells[idx]
    }

    pub fn put_str(&mut self, x: u16, y: u16, max_w: u16, text: &str, style: Style) {
        let Style {
            fg, bg, bold, ..
        } = style;
        let mut col = 0u16;
        for ch in text.chars() {
            let cw = ch.width().unwrap_or(1) as u16;
            if cw == 0 {
                continue;
            }
            if col + cw > max_w {
                break;
            }
            self.set(
                x + col,
                y,
                Cell {
                    ch,
                    width: cw as u8,
                    fg,
                    bg,
                    bold,
                    reverse: false,
                    underline: false,
                },
            );
            if cw == 2 {
                self.set(
                    x + col + 1,
                    y,
                    Cell {
                        ch: ' ',
                        width: 0,
                        fg,
                        bg,
                        bold,
                        reverse: false,
                        underline: false,
                    },
                );
            }
            col += cw;
        }
    }

    /// Draw `text` starting `skip_cols` display columns into it, clipping to
    /// `max_w` columns on screen. Used for horizontally scrolled minibuffers.
    pub fn put_str_scrolled(
        &mut self,
        x: u16,
        y: u16,
        max_w: u16,
        text: &str,
        style: Style,
        skip_cols: usize,
    ) {
        let Style {
            fg, bg, bold, ..
        } = style;
        let mut col = 0usize;
        for ch in text.chars() {
            let cw = ch.width().unwrap_or(1);
            if cw == 0 {
                continue;
            }
            if col + cw <= skip_cols {
                col += cw;
                continue;
            }
            if col < skip_cols {
                // A wide character straddles the left edge; skip it.
                col += cw;
                continue;
            }
            let screen_col = col - skip_cols;
            if screen_col + cw > max_w as usize {
                break;
            }
            self.set(
                x + screen_col as u16,
                y,
                Cell {
                    ch,
                    width: cw as u8,
                    fg,
                    bg,
                    bold,
                    reverse: false,
                    underline: false,
                },
            );
            if cw == 2 {
                self.set(
                    x + screen_col as u16 + 1,
                    y,
                    Cell {
                        ch: ' ',
                        width: 0,
                        fg,
                        bg,
                        bold,
                        reverse: false,
                        underline: false,
                    },
                );
            }
            col += cw;
        }
    }
}

/// A complete rendered frame. Independent of any terminal; a backend presents
/// it to the actual display.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub width: u16,
    pub height: u16,
    pub cells: Vec<Cell>,
    pub cursor: (u16, u16),
    pub cursor_visible: bool,
}

fn draw_cell(
    buf: &mut ScreenBuf,
    vp: Viewport,
    col: u16,
    y: u16,
    ch: char,
    width: u8,
    style: Style,
) {
    if vp.w == 0 {
        return;
    }
    let sx = col as i32 - vp.hscroll as i32;
    if sx < 0 {
        return;
    }
    let sx = sx as u16;
    if sx >= vp.w {
        return;
    }
    if width == 2 && sx + 1 >= vp.w {
        return;
    }
    let Style {
        fg,
        bg,
        bold,
        underline,
    } = style;
    buf.set(
        vp.x + sx,
        y,
        Cell {
            ch,
            width,
            fg,
            bg,
            bold,
            reverse: false,
            underline,
        },
    );
    if width == 2 {
        buf.set(
            vp.x + sx + 1,
            y,
            Cell {
                ch: ' ',
                width: 0,
                fg,
                bg,
                bold,
                reverse: false,
                underline,
            },
        );
    }
}

#[derive(Clone, Copy)]
struct CompileLineStyle {
    kind: ErrorKind,
    span: (usize, usize),
    path_span: (usize, usize),
    line_span: (usize, usize),
    col_span: Option<(usize, usize)>,
}

fn kind_color(theme: &Theme, kind: ErrorKind) -> Color {
    match kind {
        ErrorKind::Error => theme.error_fg,
        ErrorKind::Warning => theme.warning_fg,
        ErrorKind::Note => theme.note_fg,
    }
}

/// Find a compiler-style severity word after a parsed location, e.g.
/// `file:12:5: error: ...`. Requires the word to follow a colon so ordinary
/// grep match text containing "error" is not treated as a severity marker.
fn find_severity_span(line: &str, from_char: usize, needle: &str) -> Option<(usize, usize)> {
    let from = line
        .char_indices()
        .nth(from_char)
        .map(|(i, _)| i)
        .unwrap_or(line.len());
    let mut search = from.min(line.len());
    while let Some(off) = line[search..].find(needle) {
        let start = search + off;
        let end = start + needle.len();
        let after_ok = match line[end..].chars().next() {
            Some(c) => c == ':' || c == '[' || c.is_whitespace(),
            None => true,
        };
        if after_ok && line[..start].trim_end().ends_with(':') {
            return Some((
                crate::buffer::str_byte_to_char(line, start),
                crate::buffer::str_byte_to_char(line, end),
            ));
        }
        search = end;
    }
    None
}

pub struct Renderer {
    buf: ScreenBuf,
    pub theme: Theme,
    line_scratch: String,
    gutter_scratch: String,
    bottom_scratch: String,
    row_spans: Vec<RowSpan>,
    win_ids: Vec<WindowId>,
}

impl Renderer {
    pub fn new(width: u16, height: u16) -> Self {
        let theme = Theme::gruber_darker();
        Self {
            buf: ScreenBuf::new(width, height, theme.fg, theme.bg),
            theme,
            line_scratch: String::new(),
            gutter_scratch: String::new(),
            bottom_scratch: String::new(),
            row_spans: Vec::new(),
            win_ids: Vec::new(),
        }
    }

    pub fn resize(&mut self, width: u16, height: u16) {
        if self.buf.width != width || self.buf.height != height {
            self.buf = ScreenBuf::new(width, height, self.theme.fg, self.theme.bg);
        }
    }

    pub fn render(&mut self, editor: &mut Editor) -> Frame {
        let mut frame = Frame {
            width: 0,
            height: 0,
            cells: Vec::new(),
            cursor: (0, 0),
            cursor_visible: true,
        };
        self.render_into(editor, &mut frame);
        frame
    }

    /// Render into an existing `Frame`, swapping cell buffers with the
    /// renderer so a typical frame performs no full-screen allocation or
    /// clone.
    pub fn render_into(&mut self, editor: &mut Editor, frame: &mut Frame) {
        let w = editor.term_width;
        let h = editor.term_height;
        self.theme = editor.theme;
        self.resize(w, h);
        self.buf.clear(self.theme.fg, self.theme.bg);

        let dividers = editor.layout();
        let active_win_id = editor.active_window;
        let mut cursor_pos = (0u16, 0u16);

        // Render each window leaf.
        let mut win_ids = std::mem::take(&mut self.win_ids);
        win_ids.clear();
        editor.windows.collect_ids(&mut win_ids);
        for &wid in &win_ids {
            let Some(win) = editor.windows.find(wid).cloned() else {
                continue;
            };
            if win.rect.width == 0 || win.rect.height == 0 {
                continue;
            }
            let is_active = wid == active_win_id;
            if let Some(pos) = self.render_window(editor, &win, is_active)
                && is_active
            {
                cursor_pos = pos;
            }
        }
        self.win_ids = win_ids;

        // Render vertical split dividers.
        for div in dividers {
            self.render_divider(div);
        }

        // Render in-buffer completion popup over the windows, before the
        // bottom echo/minibuffer row and cursor.
        let buffer_cursor = cursor_pos;
        self.render_completion_popup(editor, buffer_cursor);

        // Render echo area / minibuffer on the bottom row.
        if let Some(mini_cursor) = self.render_bottom_row(editor) {
            cursor_pos = mini_cursor;
        }

        // Draw the cursor as an explicitly themed block cell so its color
        // does not depend on the character/terminal under it.
        if editor.cursor_visible && cursor_pos.0 < w && cursor_pos.1 < h {
            let idx = cursor_pos.1 as usize * w as usize + cursor_pos.0 as usize;
            let width = self.buf.cells[idx].width;
            let cell = &mut self.buf.cells[idx];
            cell.fg = self.theme.cursor_fg;
            cell.bg = self.theme.cursor_bg;
            cell.bold = false;
            if width == 2 && cursor_pos.0 + 1 < w {
                let cont = &mut self.buf.cells[idx + 1];
                cont.fg = self.theme.cursor_fg;
                cont.bg = self.theme.cursor_bg;
            }
        }

        std::mem::swap(&mut frame.cells, &mut self.buf.cells);
        frame.width = self.buf.width;
        frame.height = self.buf.height;
        frame.cursor = cursor_pos;
        frame.cursor_visible = editor.cursor_visible;
    }

    fn render_divider(&mut self, div: Divider) {
        for dy in 0..div.height {
            self.buf.set(
                div.x,
                div.y + dy,
                Cell {
                    ch: '│',
                    width: 1,
                    fg: self.theme.border_fg,
                    bg: self.theme.bg,
                    bold: false,
                    reverse: false,
                    underline: false,
                },
            );
        }
    }

    fn render_window(&mut self, editor: &mut Editor, win: &Window, is_active: bool) -> Option<(u16, u16)> {
        let rect = win.rect;
        let text_h = rect.text_height();
        let show_linums = editor.show_line_numbers;
        let whitespace_mode = editor.whitespace_mode;
        let truncate = editor.truncate_lines;
        let macro_recording = editor.macro_recording.is_some();
        let theme = self.theme;

        let Editor {
            buffers,
            isearch,
            query_replace,
            compilation,
            ..
        } = editor;
        let isearch = isearch.as_ref();
        let query_replace = query_replace.as_ref();
        let compilation = compilation.as_ref();

        let isearch_cur: Option<(usize, usize)> = if is_active {
            isearch.and_then(|s| s.current_match())
        } else {
            None
        };
        let qr_cur: Option<(usize, usize)> = if is_active {
            query_replace.and_then(|q| q.current)
        } else {
            None
        };

        let buf = buffers.iter_mut().find(|b| b.id == win.buffer_id)?;
        let mut line_scratch = std::mem::take(&mut self.line_scratch);
        let mut gutter_scratch = std::mem::take(&mut self.gutter_scratch);
        let mut row_spans = std::mem::take(&mut self.row_spans);
        let total_lines = buf.text.line_count();
        let top = buf.pin(win.top_pin).min(buf.text.len_chars());
        let top_line = buf.text.pos_to_line(top);
        let visible_matches = if is_active && isearch.is_some() {
            let last_visible = top_line
                .saturating_add(text_h)
                .min(total_lines.saturating_sub(1));
            let view_start = buf.text.line_start(top_line);
            let view_end = buf.text.line_range_with_nl(last_visible).1;
            isearch
                .map(|s| s.matches_in_range(&buf.text, view_start, view_end))
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let isearch_matches: &[(usize, usize)] = visible_matches.as_slice();
        let point = if is_active {
            buf.point
        } else {
            buf.pin(win.point_pin)
        }
        .min(buf.text.len_chars());
        let pt_line = buf.text.pos_to_line(point);
        let region = if is_active { buf.active_region() } else { None };
        let tab_width = buf.tab_width.max(1);
        let mode = buf.major_mode;

        let gutter_w = layout::line_number_gutter_width(pt_line, text_h, show_linums);
        let content_x = rect.x + gutter_w;
        let content_w = rect.width.saturating_sub(gutter_w);
        let pt_col = {
            let ls = buf.text.line_start(pt_line);
            buf.text.append_line_into(pt_line, &mut line_scratch);
            layout::point_visual_position(
                &line_scratch,
                point.saturating_sub(ls),
                content_w,
                tab_width,
                truncate,
            )
            .1 as usize
        };
        let hs: u16 = if truncate {
            win.hscroll.min(u16::MAX as usize) as u16
        } else {
            0
        };
        let viewport = Viewport {
            x: content_x,
            w: content_w,
            hscroll: hs,
        };

        let mut cursor_pos = (content_x, rect.y);
        let mut cursor_set = false;

        let mut row = 0usize;
        let mut line_idx = top_line;
        while row < text_h && line_idx < total_lines {
            let (l_start, l_end) = buf.text.line_range(line_idx);
            let (_, l_end_nl) = buf.text.line_range_with_nl(line_idx);
            let newline_in_region = l_end_nl > l_end
                && region.is_some_and(|(rs, re)| rs <= l_end && l_end < re);
            buf.text.append_line_into(line_idx, &mut line_scratch);
            let line_str = line_scratch.as_str();
            let spans = buf.syntax_spans_at(line_idx);
            let compile_style = if mode == ModeId::Compilation {
                compilation.and_then(|c| {
                    let i = c.errors.partition_point(|e| e.buf_line < line_idx);
                    c.errors
                        .get(i)
                        .filter(|e| e.buf_line == line_idx)
                        .map(|e| CompileLineStyle {
                            kind: e.kind,
                            span: e.span,
                            path_span: e.path_span,
                            line_span: e.line_span,
                            col_span: e.col_span,
                        })
                })
            } else {
                None
            };
            let ansi_spans: &[AnsiSpan] = if mode == ModeId::Compilation {
                compilation
                    .and_then(|c| c.ansi_lines.get(&line_idx))
                    .map(Vec::as_slice)
                    .unwrap_or(&[])
            } else {
                &[]
            };
            // Precompute compilation-mode line-level accents (headers,
            // started command, finished/abnormal status, leading severity).
            let mut line_whole_style: Option<(Color, bool)> = None;
            let mut start_prefix_end = 0usize;
            let mut start_cmd_start = 0usize;
            let mut leading_severity: Option<(usize, usize, ErrorKind)> = None;
            let mut severity_span: Option<(usize, usize)> = None;
            if mode == ModeId::Compilation {
                let line_char_len = line_str.chars().count();
                let line_lead = line_char_len - line_str.trim_start().chars().count();
                let line_trimmed = line_str.trim_start();
                if line_trimmed.starts_with("-*- mode:") {
                    line_whole_style = Some((theme.comment_fg, false));
                } else if line_trimmed.starts_with("Compilation started:")
                    || line_trimmed.starts_with("Grep started:")
                {
                    let prefix = if line_trimmed.starts_with("Compilation started:") {
                        "Compilation started:"
                    } else {
                        "Grep started:"
                    };
                    let prefix_len = prefix.chars().count();
                    start_prefix_end = line_lead + prefix_len;
                    let rest = line_trimmed.strip_prefix(prefix).unwrap_or("");
                    let cmd_off = rest.chars().take_while(|c| c.is_whitespace()).count();
                    start_cmd_start = start_prefix_end + cmd_off;
                } else if line_trimmed.starts_with("Grep finished with no matches")
                    || line_trimmed.starts_with("Compilation killed")
                {
                    line_whole_style = Some((theme.warning_fg, true));
                } else if line_trimmed.starts_with("Compilation finished")
                    || line_trimmed.starts_with("Grep finished")
                {
                    line_whole_style = Some((theme.type_fg, true));
                } else if line_trimmed.contains("exited abnormally")
                    || line_trimmed.contains("terminated by signal")
                    || line_trimmed.starts_with("Compilation error:")
                    || line_trimmed.starts_with("Compilation failed:")
                {
                    line_whole_style = Some((theme.error_fg, true));
                }
                if compile_style.is_none() {
                    if line_trimmed.starts_with("error") {
                        leading_severity = Some((line_lead, line_lead + 5, ErrorKind::Error));
                    } else if line_trimmed.starts_with("warning") {
                        leading_severity = Some((line_lead, line_lead + 7, ErrorKind::Warning));
                    } else if line_trimmed.starts_with("note") {
                        leading_severity = Some((line_lead, line_lead + 4, ErrorKind::Note));
                    }
                } else if let Some(info) = compile_style {
                    let needle = match info.kind {
                        ErrorKind::Error => "error",
                        ErrorKind::Warning => "warning",
                        ErrorKind::Note => "note",
                    };
                    let from = info.span.1.min(line_char_len);
                    severity_span = find_severity_span(line_str, from, needle);
                }
            }
            layout::layout_line_rows_into(
                line_str,
                content_w,
                tab_width,
                truncate,
                &mut row_spans,
            );
            let start_row_idx = if line_idx == top_line {
                let off = top.saturating_sub(l_start);
                layout::row_index_for_pos(&row_spans, off)
            } else {
                0
            };

            let line_base_row = row;
            if is_active
                && line_idx == pt_line
                && point >= l_start
                && point <= l_end
                && content_w > 0
            {
                let (prow, pcol) = layout::point_visual_position(
                    line_str,
                    point - l_start,
                    content_w,
                    tab_width,
                    truncate,
                );
                if prow >= start_row_idx {
                    let screen_row = line_base_row + (prow - start_row_idx);
                    if screen_row < text_h {
                        let display_col = if truncate {
                            pcol.saturating_sub(hs)
                        } else {
                            pcol
                        };
                        let cx = content_x + display_col.min(content_w.saturating_sub(1));
                        cursor_pos = (cx, rect.y + screen_row as u16);
                        cursor_set = true;
                    }
                }
            }

            let mut match_cursor = if is_active {
                isearch_matches.partition_point(|&(_, e)| e <= l_start)
            } else {
                0
            };
            for (row_idx, span) in row_spans.iter().enumerate().skip(start_row_idx) {
                if row >= text_h {
                    break;
                }
                let screen_y = rect.y + row as u16;
                if show_linums {
                    if row_idx == 0 {
                        let distance = line_idx.abs_diff(pt_line);
                        let label = if distance == 0 { line_idx + 1 } else { distance };
                        gutter_scratch.clear();
                        let _ = write!(
                            gutter_scratch,
                            "{label:>width$} ",
                            width = gutter_w as usize - 1
                        );
                        self.buf.put_str(
                            rect.x,
                            screen_y,
                            gutter_w,
                            &gutter_scratch,
                            Style::plain(theme.linenum_fg, theme.bg),
                        );
                    } else {
                        self.buf.fill_row_char(
                            rect.x,
                            screen_y,
                            gutter_w,
                            ' ',
                            Style::plain(theme.linenum_fg, theme.bg),
                        );
                    }
                }

                if content_w > 0 {
                    let span = *span;
                    let mut col: u16 = 0;
                    let mut span_idx = spans.partition_point(|s| s.end <= span.start);
                    let mut ansi_idx = ansi_spans.partition_point(|s| s.end <= span.start);
                    let span_len = span.end.saturating_sub(span.start);
                    for (offset, ch) in line_str
                        .chars()
                        .skip(span.start)
                        .take(span_len)
                        .enumerate()
                    {
                        let char_in_line = span.start + offset;
                        let abs_byte = l_start + char_in_line;
                        while span_idx < spans.len() && spans[span_idx].end <= char_in_line {
                            span_idx += 1;
                        }
                        let tok_kind = if span_idx < spans.len()
                            && spans[span_idx].start <= char_in_line
                            && char_in_line < spans[span_idx].end
                        {
                            spans[span_idx].kind
                        } else {
                            TokenKind::Default
                        };
                        let mut fg = theme.token_fg(tok_kind);
                        if whitespace_mode && (ch == ' ' || ch == '\t') {
                            fg = theme.linenum_fg;
                        }
                        let mut bg = theme.bg;
                        let mut bold = matches!(
                            tok_kind,
                            TokenKind::Keyword | TokenKind::Heading | TokenKind::Directory
                        );
                        let mut underline = false;
                        if let Some(info) = compile_style {
                            if char_in_line >= info.span.0 && char_in_line < info.span.1 {
                                underline = true;
                                fg = theme.comment_fg;
                            }
                            if char_in_line >= info.path_span.0
                                && char_in_line < info.path_span.1
                            {
                                fg = theme.dir_fg;
                                bold = true;
                            } else if (char_in_line >= info.line_span.0
                                && char_in_line < info.line_span.1)
                                || info.col_span.is_some_and(|(s, e)| {
                                    char_in_line >= s && char_in_line < e
                                })
                            {
                                fg = theme.number_fg;
                            }
                        }
                        if let Some((s, e)) = severity_span
                            && char_in_line >= s
                            && char_in_line < e
                            && let Some(info) = compile_style
                        {
                            fg = kind_color(&theme, info.kind);
                            bold = true;
                        }
                        if let Some((fg2, bold2)) = line_whole_style {
                            fg = fg2;
                            bold = bold2;
                        }
                        if start_prefix_end > 0 {
                            if char_in_line < start_prefix_end {
                                fg = theme.comment_fg;
                                bold = false;
                            } else if char_in_line >= start_cmd_start {
                                fg = theme.string_fg;
                                bold = false;
                            }
                        }
                        if let Some((s, e, kind)) = leading_severity
                            && char_in_line >= s
                            && char_in_line < e
                        {
                            fg = kind_color(&theme, kind);
                            bold = true;
                        }
                        while ansi_idx < ansi_spans.len()
                            && ansi_spans[ansi_idx].end <= char_in_line
                        {
                            ansi_idx += 1;
                        }
                        if ansi_idx < ansi_spans.len()
                            && ansi_spans[ansi_idx].start <= char_in_line
                        {
                            let st = ansi_spans[ansi_idx].style;
                            if let Some(c) = st.fg {
                                fg = c;
                            }
                            if let Some(c) = st.bg {
                                bg = c;
                            }
                            if st.bold {
                                bold = true;
                            }
                            if st.underline {
                                underline = true;
                            }
                            if st.reverse {
                                std::mem::swap(&mut fg, &mut bg);
                            }
                        }
                        if let Some((rs, re)) = region
                            && abs_byte >= rs
                            && abs_byte < re
                        {
                            bg = theme.region_bg;
                        }
                        // Matches are sorted and non-overlapping, so a
                        // forward cursor avoids a binary search per character.
                        while match_cursor < isearch_matches.len()
                            && isearch_matches[match_cursor].1 <= abs_byte
                        {
                            match_cursor += 1;
                        }
                        if match_cursor < isearch_matches.len()
                            && isearch_matches[match_cursor].0 <= abs_byte
                        {
                            fg = theme.isearch_fg;
                            bg = theme.isearch_bg;
                            bold = false;
                        }
                        if let Some((s, e)) = isearch_cur.or(qr_cur)
                            && abs_byte >= s
                            && abs_byte < e
                        {
                            fg = theme.isearch_current_fg;
                            bg = theme.isearch_current_bg;
                            bold = true;
                        }

                        let (disp_ch, disp_w, alt_str) = if ch == '\t' {
                            let next_stop = ((col as usize / tab_width) + 1) * tab_width;
                            let sw = (next_stop - col as usize).max(1) as u16;
                            (' ', sw, None)
                        } else if ch == ' ' && whitespace_mode {
                            ('⋅', 1, None)
                        } else if (ch as u32) < 0x20 {
                            let caret = char::from_u32((ch as u32) + 0x40).unwrap_or('?');
                            ('^', 2, Some(caret))
                        } else if ch == '\x7f' {
                            ('^', 2, Some('?'))
                        } else {
                            (ch, ch.width().unwrap_or(1) as u16, None)
                        };

                        if ch == '\t' {
                            for dx in 0..disp_w {
                                draw_cell(
                                    &mut self.buf,
                                    viewport,
                                    col + dx,
                                    screen_y,
                                    if whitespace_mode && dx == 0 { '»' } else { ' ' },
                                    1,
                                    Style {
                                        fg,
                                        bg,
                                        bold: false,
                                        underline,
                                    },
                                );
                            }
                        } else if let Some(caret) = alt_str {
                            draw_cell(
                                &mut self.buf,
                                viewport,
                                col,
                                screen_y,
                                '^',
                                1,
                                Style {
                                    fg: theme.preproc_fg,
                                    bg,
                                    bold: false,
                                    underline,
                                },
                            );
                            draw_cell(
                                &mut self.buf,
                                viewport,
                                col + 1,
                                screen_y,
                                caret,
                                1,
                                Style {
                                    fg: theme.preproc_fg,
                                    bg,
                                    bold: false,
                                    underline,
                                },
                            );
                        } else if disp_w > 0 {
                            draw_cell(
                                &mut self.buf,
                                viewport,
                                col,
                                screen_y,
                                disp_ch,
                                disp_w as u8,
                                Style {
                                    fg,
                                    bg,
                                    bold,
                                    underline,
                                },
                            );
                        }
                        col = col.saturating_add(disp_w);
                    }

                    // Emacs-like full-line region highlight: when the newline
                    // ending this line is inside the region, extend the region
                    // background to the right edge of the window.
                    if newline_in_region {
                        let start_col = col.saturating_sub(hs).min(content_w);
                        self.buf.fill_row_char(
                            content_x + start_col,
                            screen_y,
                            content_w - start_col,
                            ' ',
                            Style::plain(theme.fg, theme.region_bg),
                        );
                    }

                }
                row += 1;
            }
            line_idx += 1;
        }

        if is_active && !cursor_set && content_w > 0 && text_h > 0 {
            cursor_pos = (
                content_x + content_w.saturating_sub(1),
                rect.y + (text_h - 1) as u16,
            );
        }

        // Render mode line.
        let ml_y = rect.modeline_y();
        let (ml_fg, ml_bg) = if is_active {
            (theme.modeline_active_fg, theme.modeline_active_bg)
        } else {
            (theme.modeline_inactive_fg, theme.modeline_inactive_bg)
        };
        let status = match (buf.read_only, buf.modified) {
            (true, true) => "%*",
            (true, false) => "%%",
            (false, true) => "**",
            (false, false) => "--",
        };
        let def_marker = if is_active && macro_recording {
            " Def"
        } else {
            ""
        };
        gutter_scratch.clear();
        let _ = write!(gutter_scratch, "-U:{status}- {}   ", buf.name);
        if total_lines <= text_h {
            gutter_scratch.push_str("All");
        } else if top_line == 0 {
            gutter_scratch.push_str("Top");
        } else if top_line + text_h >= total_lines {
            gutter_scratch.push_str("Bot");
        } else {
            let _ = write!(gutter_scratch, "{}%", (top_line * 100) / total_lines.max(1));
        }
        let _ = write!(
            gutter_scratch,
            " ({}, {})  ({}{def_marker})",
            pt_line + 1,
            pt_col + 1,
            mode.name(),
        );
        self.buf.fill_row_char(
            rect.x,
            ml_y,
            rect.width,
            ' ',
            Style::plain(ml_fg, ml_bg),
        );
        self.buf.put_str(
            rect.x,
            ml_y,
            rect.width,
            &gutter_scratch,
            Style {
                bold: is_active,
                ..Style::plain(ml_fg, ml_bg)
            },
        );

        self.line_scratch = line_scratch;
        self.gutter_scratch = gutter_scratch;
        self.row_spans = row_spans;
        Some(cursor_pos)
    }

    /// Draw `text` clipped to `max_width` columns, appending an ellipsis when
    /// it does not fit. Avoids allocating a fitted copy per popup row.
    fn put_popup_text(
        &mut self,
        x: u16,
        y: u16,
        max_width: usize,
        text: &str,
        style: Style,
    ) {
        if max_width == 0 {
            return;
        }
        let total: usize = text
            .chars()
            .map(|c| UnicodeWidthChar::width(c).unwrap_or(1))
            .sum();
        if total <= max_width {
            self.buf.put_str(x, y, max_width as u16, text, style);
            return;
        }
        let mut used = 0usize;
        let mut cut = 0usize;
        for (idx, ch) in text.char_indices() {
            let w = UnicodeWidthChar::width(ch).unwrap_or(1);
            if used + w >= max_width {
                break;
            }
            used += w;
            cut = idx + ch.len_utf8();
        }
        self.buf.put_str(x, y, max_width as u16, &text[..cut], style);
        if used < max_width {
            self.buf.put_str(
                x + used as u16,
                y,
                (max_width - used) as u16,
                "…",
                style,
            );
        }
    }

    fn render_completion_popup(&mut self, editor: &Editor, cursor_pos: (u16, u16)) {
        let Some(popup) = editor.completion.as_ref() else {
            return;
        };
        if popup.candidates.is_empty() || editor.minibuffer.is_some() {
            return;
        }
        let w = self.buf.width;
        let area_h = self.buf.height.saturating_sub(1);
        if w < 3 || area_h < 3 {
            return;
        }

        let max_visible = 8usize;
        let visible_rows = popup.candidates.len().min(max_visible);
        let box_h = (visible_rows + 2).min(area_h as usize);
        if box_h < 3 {
            return;
        }
        let visible_rows = box_h - 2;

        let max_name_w = popup
            .candidates
            .iter()
            .map(|c| {
                c.display
                    .chars()
                    .map(|ch| UnicodeWidthChar::width(ch).unwrap_or(1))
                    .sum::<usize>()
            })
            .max()
            .unwrap_or(0);
        // Minimal box: top/bottom rules, vertical side borders, and text
        // directly attached to the left border with no inner padding.
        let box_w = (max_name_w + 2).clamp(3, w as usize) as u16;
        let inner_w = box_w.saturating_sub(2) as usize;

        let start_idx = if popup.selected_idx >= visible_rows {
            popup.selected_idx + 1 - visible_rows
        } else {
            0
        };

        let cursor_y = cursor_pos.1;
        let below = cursor_y.saturating_add(1);
        let y = if below + box_h as u16 <= area_h {
            below
        } else if cursor_y >= box_h as u16 {
            cursor_y.saturating_sub(box_h as u16)
        } else {
            0
        };
        let x = if cursor_pos.0 + box_w <= w {
            cursor_pos.0
        } else {
            w.saturating_sub(box_w)
        };

        let theme = self.theme;
        let bg = theme.bg;
        let fg = theme.fg;
        let border_fg = theme.border_fg;

        // Fill the whole popup box so underlying buffer text cannot show
        // through; then draw the border and rows.
        for row in 0..box_h as u16 {
            self.buf
                .fill_row_char(x, y + row, box_w, ' ', Style::plain(fg, bg));
        }
        self.buf.fill_row_char(
            x,
            y,
            box_w,
            '_',
            Style::plain(border_fg, bg),
        );
        self.buf.fill_row_char(
            x,
            y + box_h as u16 - 1,
            box_w,
            '‾',
            Style::plain(border_fg, bg),
        );

        for row in 0..visible_rows {
            let row_y = y + 1 + row as u16;
            let idx = start_idx + row;
            let Some(cand) = popup.candidates.get(idx) else {
                break;
            };
            let selected = idx == popup.selected_idx;
            let row_bg = if selected { theme.region_bg } else { bg };
            self.buf
                .fill_row_char(x, row_y, box_w, ' ', Style::plain(fg, row_bg));
            self.buf
                .put_str(x, row_y, 1, "|", Style::plain(border_fg, bg));
            if box_w >= 2 {
                self.buf
                    .put_str(x + box_w - 1, row_y, 1, "|", Style::plain(border_fg, bg));
            }
            self.put_popup_text(
                x + 1,
                row_y,
                inner_w,
                &cand.display,
                Style {
                    bold: selected,
                    ..Style::plain(fg, row_bg)
                },
            );
        }
    }

    fn render_bottom_row(&mut self, editor: &Editor) -> Option<(u16, u16)> {
        let y = editor.term_height.saturating_sub(1);
        let w = editor.term_width;
        let theme = self.theme;
        let mut scratch = std::mem::take(&mut self.bottom_scratch);

        if let Some(mini) = &editor.minibuffer {
            scratch.clear();
            scratch.push_str(&mini.prompt);
            for chunk in mini.input.chunks() {
                scratch.push_str(chunk);
            }
            let prompt_w = mini
                .prompt
                .chars()
                .map(|c| c.width().unwrap_or(1))
                .sum::<usize>();
            let input_total_w = mini
                .input
                .chunks()
                .flat_map(str::chars)
                .map(|c| c.width().unwrap_or(1))
                .sum::<usize>();
            let input_w = mini
                .input
                .chars_in_range(0, mini.point)
                .map(|c| c.width().unwrap_or(1))
                .sum::<usize>();
            let cursor_abs = prompt_w + input_w;
            let view_off = if cursor_abs >= w as usize {
                cursor_abs + 1 - w as usize
            } else {
                0
            };
            self.buf.put_str_scrolled(
                0,
                y,
                w,
                &scratch,
                Style::plain(theme.fg, theme.bg),
                view_off,
            );

            // Render horizontal fido-mode inline completions after the input.
            let mut x = (prompt_w + input_total_w)
                .saturating_sub(view_off)
                .min(w as usize) as u16;
            if mini.mode.shows_inline_completions() && x.saturating_add(4) < w {
                if mini.candidates.is_empty() {
                    if !mini.input.is_empty() && !mini.mode.is_history_only() {
                        self.buf.put_str(
                            x,
                            y,
                            w.saturating_sub(x),
                            " [No match]",
                            Style::plain(theme.error_fg, theme.bg),
                        );
                    }
                } else if mini.candidates.len() == 1 {
                    scratch.clear();
                    scratch.push_str(" [");
                    scratch.push_str(&mini.candidates[0].display);
                    scratch.push(']');
                    let fg = if mini.candidates[0].display.ends_with('/')
                        || mini.candidates[0].display == "."
                    {
                        theme.dir_fg
                    } else {
                        theme.type_fg
                    };
                    self.buf.put_str(
                        x,
                        y,
                        w.saturating_sub(x),
                        &scratch,
                        Style {
                            bold: true,
                            ..Style::plain(fg, theme.bg)
                        },
                    );
                } else {
                    self.buf.put_str(
                        x,
                        y,
                        w - x,
                        " {",
                        Style::plain(theme.comment_fg, theme.bg),
                    );
                    x += 2;
                    let total = mini.candidates.len();
                    let max_x = w.saturating_sub(1);
                    for offset in 0..total {
                        if x >= max_x {
                            break;
                        }
                        let idx = (mini.selected_idx + offset) % total;
                        let name = &mini.candidates[idx].display;
                        let name_w = name.chars().map(|c| c.width().unwrap_or(1)).sum::<usize>() as u16;
                        if offset > 0 {
                            if x + 3 + name_w > max_x {
                                self.buf.put_str(
                                    x,
                                    y,
                                    max_x.saturating_sub(x),
                                    "…",
                                    Style::plain(theme.comment_fg, theme.bg),
                                );
                                x = (x + 1).min(max_x);
                                break;
                            }
                            self.buf.put_str(
                                x,
                                y,
                                max_x.saturating_sub(x),
                                " | ",
                                Style::plain(theme.comment_fg, theme.bg),
                            );
                            x += 3;
                        }
                        let avail = max_x.saturating_sub(x);
                        let is_first = offset == 0;
                        let fg = if name.ends_with('/') || name == "." {
                            theme.dir_fg
                        } else if is_first {
                            theme.type_fg
                        } else {
                            theme.fg
                        };
                        self.buf.put_str(
                            x,
                            y,
                            avail,
                            name,
                            Style {
                                bold: is_first,
                                ..Style::plain(fg, theme.bg)
                            },
                        );
                        x = (x + name_w).min(max_x);
                    }
                    if x < w {
                        self.buf.put_str(
                            x,
                            y,
                            w - x,
                            "}",
                            Style::plain(theme.comment_fg, theme.bg),
                        );
                    }
                }
            }

            let cx = cursor_abs
                .saturating_sub(view_off)
                .min(w.saturating_sub(1) as usize) as u16;
            self.bottom_scratch = scratch;
            return Some((cx, y));
        }

        if let Some(is) = &editor.isearch {
            scratch.clear();
            is.write_prompt(&mut scratch);
            let fg = if is.failing { theme.error_fg } else { theme.fg };
            self.buf
                .put_str(0, y, w, &scratch, Style::plain(fg, theme.bg));
            let cx = scratch
                .chars()
                .map(|c| c.width().unwrap_or(1))
                .sum::<usize>()
                .min(w.saturating_sub(1) as usize) as u16;
            self.bottom_scratch = scratch;
            return Some((cx, y));
        }

        if let Some(qr) = &editor.query_replace {
            scratch.clear();
            qr.write_prompt(&mut scratch);
            self.buf
                .put_str(0, y, w, &scratch, Style::plain(theme.fg, theme.bg));
            self.bottom_scratch = scratch;
            return None;
        }

        if let Some(msg) = &editor.echo_msg {
            self.buf
                .put_str(0, y, w, msg, Style::plain(theme.fg, theme.bg));
        }
        self.bottom_scratch = scratch;
        None
    }
}