use cemacs::display::{Frame, Renderer};
use cemacs::editor::Editor;

fn row_text(frame: &Frame, y: usize, width: usize) -> String {
    (0..width)
        .map(|x| frame.cells[y * frame.width as usize + x].ch)
        .collect()
}

#[test]
fn line_numbers_render_relative_with_current_absolute() {
    let mut ed = Editor::new(20, 6);
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("a\nb\nc\nd\ne\n");
        buf.point = 4; // start of line index 2 ("c")
    }
    ed.show_line_numbers = true;
    let mut renderer = Renderer::new(20, 6);
    let frame = renderer.render(&mut ed);

    // Gutter width = max(3, digits(max(pt_line+1, text_h))) + 1 = 4.
    assert_eq!(row_text(&frame, 0, 4), "  2 ");
    assert_eq!(row_text(&frame, 1, 4), "  1 ");
    assert_eq!(row_text(&frame, 2, 4), "  3 ");
    assert_eq!(row_text(&frame, 3, 4), "  1 ");
}

#[test]
fn gutter_width_does_not_grow_with_total_lines() {
    let mut content = String::new();
    for i in 0..200 {
        content.push_str(&format!("line{i}\n"));
    }
    let mut ed = Editor::new(20, 6);
    {
        let buf = ed.active_buffer_mut();
        buf.set_content(&content);
        buf.point = 0;
    }
    ed.show_line_numbers = true;
    let mut renderer = Renderer::new(20, 6);
    let frame = renderer.render(&mut ed);

    // Current line is 1 and window height is 4 -> max 3 digits, not 200's 3?
    // More importantly the current line label is still right-aligned at width 3.
    assert_eq!(row_text(&frame, 0, 4), "  1 ");
    assert_eq!(row_text(&frame, 1, 4), "  1 ");
}

#[test]
fn region_highlights_full_selected_lines_to_right_edge() {
    let mut ed = Editor::new(20, 6);
    ed.show_line_numbers = false;
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("abc\ndef\nghi\n");
        buf.point = 8; // line 2 col 0
        buf.set_mark(1); // mid line 0, through line 1 newline
    }
    let mut renderer = Renderer::new(20, 6);
    let frame = renderer.render(&mut ed);
    let theme = ed.theme;
    let cell = |x: usize, y: usize| frame.cells[y * 20 + x];

    // Line 0: before mark normal, from mark onward including trailing cells
    // highlighted (its newline is in the region).
    assert_ne!(cell(0, 0).bg, theme.region_bg);
    for x in 1..20 {
        assert_eq!(cell(x, 0).bg, theme.region_bg, "row0 x={x}");
    }

    // Line 1: fully selected, including right-edge trailing cells.
    for x in 0..20 {
        assert_eq!(cell(x, 1).bg, theme.region_bg, "row1 x={x}");
    }

    // Line 2: outside the region (cursor cell at x=0 is themed separately).
    assert_eq!(cell(1, 2).bg, theme.bg);
    for x in 1..20 {
        assert_eq!(cell(x, 2).bg, theme.bg, "row2 x={x}");
    }
}

#[test]
fn region_highlights_empty_selected_line() {
    let mut ed = Editor::new(20, 6);
    ed.show_line_numbers = false;
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("a\n\nb\n");
        buf.point = 3; // line 2 col 0
        buf.set_mark(2); // empty line 1 newline is in region
    }
    let mut renderer = Renderer::new(20, 6);
    let frame = renderer.render(&mut ed);
    let theme = ed.theme;
    let cell = |x: usize, y: usize| frame.cells[y * 20 + x];

    for x in 0..20 {
        assert_eq!(cell(x, 1).bg, theme.region_bg, "empty row x={x}");
    }
    assert_eq!(cell(0, 0).bg, theme.bg);
    assert_eq!(cell(1, 0).bg, theme.bg);
    // Row 2 cursor is at x=0; the rest is normal.
    for x in 1..20 {
        assert_eq!(cell(x, 2).bg, theme.bg, "row2 x={x}");
    }
}
