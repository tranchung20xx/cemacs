use unicode_width::UnicodeWidthChar;

use crate::buffer::Buffer;

/// A visual row inside one logical line (char range in the line).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowSpan {
    pub start: usize,
    pub end: usize,
}

/// Layout parameters shared by the renderer and window scrolling.
#[derive(Debug, Clone, Copy)]
pub struct ViewMetrics {
    pub content_width: u16,
    pub tab_width: usize,
    pub truncate: bool,
}

/// Gutter width for relative line numbers. Shared by renderer and scrolling
/// so they always compute the same content width.
pub fn line_number_gutter_width(point_line: usize, text_height: usize, enabled: bool) -> u16 {
    if !enabled {
        return 0;
    }
    let digits = (point_line + 1)
        .max(text_height)
        .max(1)
        .to_string()
        .len()
        .max(3);
    (digits + 1) as u16
}

/// Display width of a character at visual column `col`.
pub fn char_display_width(ch: char, col: u16, tab_width: usize) -> u16 {
    if ch == '\t' {
        let tw = tab_width.max(1);
        let next_stop = ((col as usize / tw) + 1) * tw;
        (next_stop - col as usize).max(1) as u16
    } else if (ch as u32) < 0x20 || ch == '\x7f' {
        2
    } else {
        ch.width().unwrap_or(1) as u16
    }
}

/// Split a logical line into visual rows according to wrap/truncate rules.
/// Always returns at least one row.
pub fn layout_line_rows(
    line: &str,
    content_width: u16,
    tab_width: usize,
    truncate: bool,
) -> Vec<RowSpan> {
    let char_len = line.chars().count();
    if content_width == 0 {
        return vec![RowSpan {
            start: 0,
            end: char_len,
        }];
    }
    let tw = tab_width.max(1);
    let mut rows = Vec::new();
    let mut row_start = 0usize;
    let mut col: u16 = 0;

    for (idx, ch) in line.chars().enumerate() {
        let w = char_display_width(ch, col, tw);
        if col.saturating_add(w) > content_width {
            if truncate {
                break;
            }
            rows.push(RowSpan {
                start: row_start,
                end: idx,
            });
            row_start = idx;
            col = char_display_width(ch, 0, tw);
        } else {
            col = col.saturating_add(w);
        }
    }
    rows.push(RowSpan {
        start: row_start,
        end: char_len,
    });
    rows
}

/// Index of the row containing char `offset` in a logical line.
pub fn row_index_for_pos(rows: &[RowSpan], offset: usize) -> usize {
    for (i, r) in rows.iter().enumerate() {
        if offset < r.end {
            return i;
        }
    }
    rows.len().saturating_sub(1)
}

/// Visual `(row_index, column)` of a char offset within a logical line.
/// The column is the raw visual column (may exceed content_width in
/// truncate mode; callers clamp for cursor drawing and use it for hscroll).
pub fn point_visual_position(
    line: &str,
    pos_in_line: usize,
    content_width: u16,
    tab_width: usize,
    truncate: bool,
) -> (usize, u16) {
    let char_len = line.chars().count();
    let pos = pos_in_line.min(char_len);
    let rows = layout_line_rows(line, content_width, tab_width, truncate);
    let mut chosen = rows.len().saturating_sub(1);
    for (i, r) in rows.iter().enumerate() {
        if pos < r.end {
            chosen = i;
            break;
        }
    }
    if pos < rows[chosen].start {
        // Clamp to row start for defensive safety.
        return (chosen, 0);
    }
    let start = rows[chosen].start;
    let tw = tab_width.max(1);
    let mut col: u16 = 0;
    for ch in line.chars().skip(start).take(pos - start) {
        col = col.saturating_add(char_display_width(ch, col, tw));
    }
    (chosen, col)
}

/// Slice a logical line from `buf` and split it into visual rows.
pub fn layout_buffer_line(
    buf: &Buffer,
    line: usize,
    view: &ViewMetrics,
) -> (usize, String, Vec<RowSpan>) {
    let (ls, le) = buf.text.line_range(line);
    let text = buf.text.slice(ls, le);
    let rows = layout_line_rows(&text, view.content_width, view.tab_width, view.truncate);
    (ls, text, rows)
}

/// Char offset within `line` for display column `target_col` in `row`.
pub fn pos_at_visual_col(
    line: &str,
    row: &RowSpan,
    target_col: usize,
    tab_width: usize,
) -> usize {
    let mut col: usize = 0;
    let mut last_start = row.start;
    let char_len = line.chars().count();
    let end = row.end.min(char_len);
    let start = row.start.min(end);
    for (offset, ch) in line.chars().skip(start).take(end - start).enumerate() {
        let abs = start + offset;
        if col >= target_col {
            return abs;
        }
        last_start = abs;
        let w = char_display_width(ch, col.min(u16::MAX as usize) as u16, tab_width) as usize;
        col = col.saturating_add(w);
    }
    if row.end >= char_len {
        char_len
    } else {
        last_start
    }
}
