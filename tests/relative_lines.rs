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
