use cemacs::display::Renderer;
use cemacs::editor::Editor;
use cemacs::modes::ModeId;

fn long_comment_editor() -> Editor {
    let mut content = String::from("/*\n");
    for _ in 0..280 {
        content.push_str("inside\n");
    }
    content.push_str("*/\nafter\n");

    let mut ed = Editor::new(20, 8);
    ed.show_line_numbers = false;
    {
        let buf = ed.active_buffer_mut();
        buf.major_mode = ModeId::Rust;
        buf.set_content(&content);
    }
    ed
}

fn point_at_line_and_show(ed: &mut Editor, line: usize) {
    let pos = {
        let buf = ed.active_buffer_mut();
        buf.text.line_start(line)
    };
    ed.active_buffer_mut().point = pos;
    ed.ensure_active_visible();
}

fn rendered_fg(ed: &mut Editor, x: usize, y: usize) -> cemacs::display::Color {
    let mut renderer = Renderer::new(20, 8);
    let frame = renderer.render(ed);
    frame.cells[y * 20 + x].fg
}

#[test]
fn highlights_block_comment_more_than_200_lines_below_start() {
    let mut ed = long_comment_editor();
    point_at_line_and_show(&mut ed, 270);
    let comment_fg = ed.theme.comment_fg;

    // All visible rows are inside the long block comment; the cursor is at
    // column 0 of the point line, so column 1 shows the plain text color.
    for y in 0..6 {
        assert_eq!(rendered_fg(&mut ed, 1, y), comment_fg, "row {y}");
    }
}

#[test]
fn syntax_cache_invalidates_on_edit_undo_and_mode_change() {
    let mut ed = long_comment_editor();
    point_at_line_and_show(&mut ed, 270);
    let comment_fg = ed.theme.comment_fg;
    let default_fg = ed.theme.fg;
    assert_eq!(rendered_fg(&mut ed, 1, 3), comment_fg);

    // Close the comment earlier in the buffer.
    let close_pos = {
        let buf = ed.active_buffer_mut();
        buf.text.line_start(260)
    };
    {
        let buf = ed.active_buffer_mut();
        buf.point = close_pos;
        buf.insert_at_point("*/", false);
    }
    point_at_line_and_show(&mut ed, 270);
    assert_eq!(rendered_fg(&mut ed, 1, 3), default_fg);

    // Undo reopens the comment and clears stale cached states.
    {
        let buf = ed.active_buffer_mut();
        assert!(buf.undo());
    }
    point_at_line_and_show(&mut ed, 270);
    assert_eq!(rendered_fg(&mut ed, 1, 3), comment_fg);

    // Changing the major mode must not reuse the Rust lexer cache.
    ed.active_buffer_mut().major_mode = ModeId::Fundamental;
    assert_eq!(rendered_fg(&mut ed, 1, 3), default_fg);
}
