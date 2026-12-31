use crate::buffer::{Buffer, BufferId, PinId};
use crate::layout::{self, RowSpan, ViewMetrics};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WindowId(pub usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SplitDir {
    /// Stacked top/bottom (`C-x 2`).
    Horizontal,
    /// Side by side (`C-x 3`).
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

impl Rect {
    /// Height available for buffer text (reserving 1 row for the mode line).
    pub fn text_height(self) -> usize {
        self.height.saturating_sub(1) as usize
    }

    pub fn modeline_y(self) -> u16 {
        self.y + self.height.saturating_sub(1)
    }
}

#[derive(Debug, Clone)]
pub struct Window {
    pub id: WindowId,
    pub buffer_id: BufferId,
    pub top_pin: PinId,
    pub point_pin: PinId,
    pub goal_col: Option<usize>,
    pub hscroll: usize,
    pub rect: Rect,
}

impl Window {
    pub fn new(
        id: WindowId,
        buffer_id: BufferId,
        point_pin: PinId,
        top_pin: PinId,
    ) -> Self {
        Self {
            id,
            buffer_id,
            top_pin,
            point_pin,
            goal_col: None,
            hscroll: 0,
            rect: Rect::default(),
        }
    }

    fn line_layout(
        buf: &mut Buffer,
        line: usize,
        view: &ViewMetrics,
    ) -> (usize, Vec<RowSpan>) {
        let (ls, le) = buf.text.line_range(line);
        let text = buf.text.slice_to_string(ls, le);
        let rows = layout::layout_line_rows(
            &text,
            view.content_width,
            view.tab_width,
            view.truncate,
        );
        (ls, rows)
    }

    /// Return the absolute byte offset of the row `remaining` visual rows
    /// above `(point_line, point_row)`, clamped at the start of the buffer.
    fn visual_row_byte_above(
        buf: &mut Buffer,
        point_line: usize,
        point_ls: usize,
        point_rows: &[RowSpan],
        point_row: usize,
        mut remaining: usize,
        view: &ViewMetrics,
    ) -> usize {
        if point_row >= remaining {
            return point_ls + point_rows[point_row - remaining].start_byte;
        }
        remaining -= point_row;
        let mut line = point_line;
        while line > 0 {
            line -= 1;
            let (ls, rows) = Self::line_layout(buf, line, view);
            let rlen = rows.len();
            if remaining <= rlen {
                let idx = rlen - remaining;
                return ls + rows[idx].start_byte;
            }
            remaining -= rlen;
        }
        0
    }

    fn point_visual_info(
        buf: &mut Buffer,
        point: usize,
        view: &ViewMetrics,
    ) -> (usize, usize, usize, Vec<RowSpan>, u16) {
        let line = buf.text.byte_to_line(point);
        let (ls, le) = buf.text.line_range(line);
        let text = buf.text.slice_to_string(ls, le);
        let rows = layout::layout_line_rows(
            &text,
            view.content_width,
            view.tab_width,
            view.truncate,
        );
        let (row, col) = layout::point_visual_position(
            &text,
            point.saturating_sub(ls),
            view.content_width,
            view.tab_width,
            view.truncate,
        );
        (line, row, ls, rows, col)
    }

    fn adjust_hscroll(&mut self, buf: &mut Buffer, point: usize, view: &ViewMetrics) {
        if !view.truncate {
            self.hscroll = 0;
            return;
        }
        let point = point.min(buf.text.len());
        let (_, _, _, _, col) = Self::point_visual_info(buf, point, view);
        let cw = view.content_width as usize;
        if cw == 0 {
            self.hscroll = 0;
            return;
        }
        let col = col as usize;
        if col < self.hscroll {
            self.hscroll = col;
        } else if col >= self.hscroll + cw {
            self.hscroll = col + 1 - cw;
        }
    }

    /// Ensure `point` is within the visible visual rows of `buf`.
    pub fn ensure_point_visible(&mut self, buf: &mut Buffer, point: usize, view: &ViewMetrics) {
        let h = self.rect.text_height();
        if h == 0 || view.content_width == 0 {
            return;
        }
        let max_len = buf.text.len();
        let top = buf.pin(self.top_pin).min(max_len);
        buf.set_pin(self.top_pin, top);
        let point = point.min(max_len);

        let top_line = buf.text.byte_to_line(top);
        let (top_lines_start, top_rows) = Self::line_layout(buf, top_line, view);
        let top_off = top.saturating_sub(top_lines_start);
        let top_row_idx = layout::row_index_for_byte(&top_rows, top_off);

        let (point_line, point_row, point_ls, point_rows, _point_col) =
            Self::point_visual_info(buf, point, view);
        let point_row_byte = point_ls + point_rows[point_row].start_byte;

        let visible = if point_row_byte < top || point < top {
            false
        } else if point_line == top_line {
            point_row >= top_row_idx && point_row - top_row_idx < h
        } else {
            let mut dist = top_rows.len().saturating_sub(top_row_idx);
            let mut below = false;
            for line in (top_line + 1)..point_line {
                if dist >= h {
                    below = true;
                    break;
                }
                let (_, rows) = Self::line_layout(buf, line, view);
                dist += rows.len();
            }
            !below && dist < h && dist + point_row < h
        };

        if !visible {
            let new_top = Self::visual_row_byte_above(
                buf,
                point_line,
                point_ls,
                &point_rows,
                point_row,
                h / 2,
                view,
            );
            buf.set_pin(self.top_pin, new_top);
        }
        self.adjust_hscroll(buf, point, view);
    }

    /// Recenter so `point` is at the given fraction/position (`0` = center, `1` = top, `2` = bottom)
    /// in visual rows.
    pub fn recenter(&mut self, buf: &mut Buffer, point: usize, mode: u8, view: &ViewMetrics) {
        let h = self.rect.text_height();
        if h == 0 || view.content_width == 0 {
            return;
        }
        let point = point.min(buf.text.len());
        let (point_line, point_row, point_ls, point_rows, _) =
            Self::point_visual_info(buf, point, view);
        let rows_before = match mode % 3 {
            0 => h / 2,
            m if m == 1 => 0,
            _ => h.saturating_sub(1),
        };
        let new_top = Self::visual_row_byte_above(
            buf,
            point_line,
            point_ls,
            &point_rows,
            point_row,
            rows_before,
            view,
        );
        buf.set_pin(self.top_pin, new_top);
        self.adjust_hscroll(buf, point, view);
    }
}

#[derive(Debug, Clone)]
pub enum WindowNode {
    Leaf(Window),
    Split {
        dir: SplitDir,
        ratio: f32,
        first: Box<WindowNode>,
        second: Box<WindowNode>,
    },
}

#[derive(Debug, Clone, Copy)]
pub struct Divider {
    pub x: u16,
    pub y: u16,
    pub height: u16,
}

impl WindowNode {
    pub fn single(win: Window) -> Self {
        WindowNode::Leaf(win)
    }

    pub fn compute_layout(&mut self, area: Rect, dividers: &mut Vec<Divider>) {
        match self {
            WindowNode::Leaf(w) => {
                w.rect = area;
            }
            WindowNode::Split {
                dir,
                ratio,
                first,
                second,
            } => {
                let r = ratio.clamp(0.15, 0.85);
                match dir {
                    SplitDir::Horizontal => {
                        if area.height < 4 {
                            first.compute_layout(area, dividers);
                            second.compute_layout(
                                Rect {
                                    x: area.x,
                                    y: area.y,
                                    width: 0,
                                    height: 0,
                                },
                                dividers,
                            );
                            return;
                        }
                        let h1 = ((area.height as f32 * r).round() as u16)
                            .clamp(2, area.height.saturating_sub(2));
                        let h2 = area.height - h1;
                        first.compute_layout(
                            Rect {
                                x: area.x,
                                y: area.y,
                                width: area.width,
                                height: h1,
                            },
                            dividers,
                        );
                        second.compute_layout(
                            Rect {
                                x: area.x,
                                y: area.y + h1,
                                width: area.width,
                                height: h2,
                            },
                            dividers,
                        );
                    }
                    SplitDir::Vertical => {
                        if area.width < 6 {
                            first.compute_layout(area, dividers);
                            second.compute_layout(
                                Rect {
                                    x: area.x,
                                    y: area.y,
                                    width: 0,
                                    height: 0,
                                },
                                dividers,
                            );
                            return;
                        }
                        let usable = area.width.saturating_sub(1);
                        let w1 = ((usable as f32 * r).round() as u16)
                            .clamp(2, usable.saturating_sub(2));
                        let w2 = usable - w1;
                        let div_x = area.x + w1;
                        dividers.push(Divider {
                            x: div_x,
                            y: area.y,
                            height: area.height,
                        });
                        first.compute_layout(
                            Rect {
                                x: area.x,
                                y: area.y,
                                width: w1,
                                height: area.height,
                            },
                            dividers,
                        );
                        second.compute_layout(
                            Rect {
                                x: div_x + 1,
                                y: area.y,
                                width: w2,
                                height: area.height,
                            },
                            dividers,
                        );
                    }
                }
            }
        }
    }

    pub fn collect_ids(&self, out: &mut Vec<WindowId>) {
        match self {
            WindowNode::Leaf(w) => out.push(w.id),
            WindowNode::Split { first, second, .. } => {
                first.collect_ids(out);
                second.collect_ids(out);
            }
        }
    }

    pub fn collect_leaves<'a>(&'a self, out: &mut Vec<&'a Window>) {
        match self {
            WindowNode::Leaf(w) => out.push(w),
            WindowNode::Split { first, second, .. } => {
                first.collect_leaves(out);
                second.collect_leaves(out);
            }
        }
    }

    pub fn collect_leaves_mut<'a>(&'a mut self, out: &mut Vec<&'a mut Window>) {
        match self {
            WindowNode::Leaf(w) => out.push(w),
            WindowNode::Split { first, second, .. } => {
                first.collect_leaves_mut(out);
                second.collect_leaves_mut(out);
            }
        }
    }

    pub fn find(&self, id: WindowId) -> Option<&Window> {
        match self {
            WindowNode::Leaf(w) => (w.id == id).then_some(w),
            WindowNode::Split { first, second, .. } => first.find(id).or_else(|| second.find(id)),
        }
    }

    pub fn find_mut(&mut self, id: WindowId) -> Option<&mut Window> {
        match self {
            WindowNode::Leaf(w) => (w.id == id).then_some(w),
            WindowNode::Split { first, second, .. } => {
                first.find_mut(id).or_else(|| second.find_mut(id))
            }
        }
    }

    pub fn split(
        &mut self,
        target: WindowId,
        dir: SplitDir,
        new_id: WindowId,
        new_point_pin: PinId,
        new_top_pin: PinId,
    ) -> bool {
        match self {
            WindowNode::Leaf(w) if w.id == target => {
                let first = WindowNode::Leaf(w.clone());
                let mut second_win = w.clone();
                second_win.id = new_id;
                second_win.point_pin = new_point_pin;
                second_win.top_pin = new_top_pin;
                let second = WindowNode::Leaf(second_win);
                *self = WindowNode::Split {
                    dir,
                    ratio: 0.5,
                    first: Box::new(first),
                    second: Box::new(second),
                };
                true
            }
            WindowNode::Leaf(_) => false,
            WindowNode::Split { first, second, .. } => {
                first.split(target, dir, new_id, new_point_pin, new_top_pin)
                    || second.split(target, dir, new_id, new_point_pin, new_top_pin)
            }
        }
    }

    /// Delete `target`. Returns `Some(next_active_id)` if deletion happened inside a split.
    pub fn delete(&mut self, target: WindowId) -> Option<WindowId> {
        let mut new_active = None;
        let replacement = match self {
            WindowNode::Leaf(_) => None,
            WindowNode::Split { first, second, .. } => {
                if matches!(first.as_ref(), WindowNode::Leaf(w) if w.id == target) {
                    let mut ids = Vec::new();
                    second.collect_ids(&mut ids);
                    new_active = ids.first().copied();
                    Some(second.clone())
                } else if matches!(second.as_ref(), WindowNode::Leaf(w) if w.id == target) {
                    let mut ids = Vec::new();
                    first.collect_ids(&mut ids);
                    new_active = ids.first().copied();
                    Some(first.clone())
                } else {
                    new_active = first.delete(target).or_else(|| second.delete(target));
                    None
                }
            }
        };
        if let Some(node) = replacement {
            *self = *node;
        }
        new_active
    }

    pub fn contains(&self, target: WindowId) -> bool {
        match self {
            WindowNode::Leaf(w) => w.id == target,
            WindowNode::Split { first, second, .. } => {
                first.contains(target) || second.contains(target)
            }
        }
    }

    pub fn resize(&mut self, target: WindowId, dir: SplitDir, delta: f32) -> bool {
        match self {
            WindowNode::Leaf(_) => false,
            WindowNode::Split {
                dir: sdir,
                ratio,
                first,
                second,
            } => {
                if first.resize(target, dir, delta) || second.resize(target, dir, delta) {
                    return true;
                }
                if *sdir == dir {
                    if first.contains(target) {
                        *ratio = (*ratio + delta).clamp(0.15, 0.85);
                        return true;
                    }
                    if second.contains(target) {
                        *ratio = (*ratio - delta).clamp(0.15, 0.85);
                        return true;
                    }
                }
                false
            }
        }
    }

    pub fn balance(&mut self) {
        if let WindowNode::Split {
            ratio,
            first,
            second,
            ..
        } = self
        {
            *ratio = 0.5;
            first.balance();
            second.balance();
        }
    }
}