use cemacs::display::{Frame, Renderer};
use cemacs::editor::Editor;
use cemacs::keymap::KeyStroke;
use cemacs::layout::{layout_line_rows, point_visual_position};

fn long_line_editor() -> Editor {
    let mut ed = Editor::new(30, 8);
    let long: String = (0..300).map(|i| (b'a' + (i % 26) as u8) as char).collect();
    ed.active_buffer_mut().set_content(&long);
    ed.active_buffer_mut().point = 0;
    ed
}

fn frame_contains_cursor(frame: &Frame) -> bool {
    // Window text height is term_height 8 - echo row 1 - mode line 1 = 6.
    let text_rows = 6u16;
    frame.cursor.1 < text_rows && frame.cursor.0 < frame.width
}

fn top_byte(ed: &Editor) -> usize {
    let pin = ed.windows.find(ed.active_window).unwrap().top_pin;
    ed.active_buffer().pin(pin)
}

#[test]
fn long_wrapped_line_scrolls_when_moving_to_end_and_back() {
    let mut ed = long_line_editor();
    let mut renderer = Renderer::new(30, 8);

    ed.handle_key(KeyStroke::ctrl('e'));
    assert_eq!(ed.active_buffer().point, 300);

    // Gutter = 4, content = 26 columns; 300 chars = 12 visual rows.
    // Point row 11 recenters to top row 11 - 6/2 = 8 (byte 208).
    let frame = renderer.render(&mut ed);
    assert!(frame_contains_cursor(&frame), "cursor out: {:?}", frame.cursor);
    assert!(top_byte(&ed) > 0);
    assert_eq!(top_byte(&ed) % 26, 0);
    assert_eq!(frame.cursor.1, 3);
    assert_eq!(frame.cursor.0, 4 + 14);

    // C-a goes back to line start and window returns to top.
    ed.handle_key(KeyStroke::ctrl('a'));
    assert_eq!(ed.active_buffer().point, 0);
    let frame = renderer.render(&mut ed);
    assert_eq!(top_byte(&ed), 0);
    assert_eq!(frame.cursor, (4, 0));

    // Moving forward with C-f across the whole line never loses the cursor.
    for _ in 0..300 {
        ed.handle_key(KeyStroke::ctrl('f'));
        if ed.active_buffer().point % 13 == 0 {
            let frame = renderer.render(&mut ed);
            assert!(frame_contains_cursor(&frame), "cursor out at point {}", ed.active_buffer().point);
        }
    }
    let frame = renderer.render(&mut ed);
    assert!(frame_contains_cursor(&frame));
    assert!(top_byte(&ed) > 0);
}

#[test]
fn moving_backwards_scrolls_up_through_wrapped_rows() {
    let mut ed = long_line_editor();
    let mut renderer = Renderer::new(30, 8);
    ed.handle_key(KeyStroke::ctrl('e'));
    assert!(top_byte(&ed) > 0);

    let mut saw_mid = false;
    for _ in 0..300 {
        ed.handle_key(KeyStroke::ctrl('b'));
        let tb = top_byte(&ed);
        if tb > 0 {
            saw_mid = true;
        }
        let frame = renderer.render(&mut ed);
        assert!(frame_contains_cursor(&frame), "cursor out: {:?}", frame.cursor);
    }
    assert!(saw_mid);
    assert_eq!(ed.active_buffer().point, 0);
    assert_eq!(top_byte(&ed), 0);
}

#[test]
fn wrapped_line_longer_than_window_with_following_line_and_page_keys() {
    let mut ed = Editor::new(30, 8);
    let mut content = String::new();
    content.push_str(&"x".repeat(300));
    content.push_str("\nshort\nlast\n");
    ed.active_buffer_mut().set_content(&content);
    ed.active_buffer_mut().point = 0;
    let mut renderer = Renderer::new(30, 8);

    ed.handle_key(KeyStroke::ctrl('e'));
    assert!(frame_contains_cursor(&renderer.render(&mut ed)));

    // C-n moves to the short line after the wrapped long line; the window
    // must still show point (recentered in visual rows).
    ed.handle_key(KeyStroke::ctrl('n'));
    let frame = renderer.render(&mut ed);
    assert!(frame_contains_cursor(&frame), "cursor out: {:?}", frame.cursor);
    let (line, _) = {
        let b = ed.active_buffer_mut();
        (b.text.byte_to_line(b.point), 0)
    };
    assert_eq!(line, 1);

    for key in [
        KeyStroke::ctrl('v'),
        KeyStroke::meta('v'),
        KeyStroke::ctrl('l'),
        KeyStroke::ctrl('l'),
        KeyStroke::ctrl('p'),
        KeyStroke::ctrl('n'),
    ] {
        ed.handle_key(key);
        let frame = renderer.render(&mut ed);
        assert!(frame_contains_cursor(&frame), "cursor out: {:?}", frame.cursor);
    }
}

#[test]
fn truncate_mode_scrolls_horizontally() {
    let mut ed = Editor::new(30, 8);
    ed.show_line_numbers = false;
    ed.truncate_lines = true;
    ed.active_buffer_mut().set_content(&"y".repeat(100));
    ed.active_buffer_mut().point = 0;
    let mut renderer = Renderer::new(30, 8);

    ed.handle_key(KeyStroke::ctrl('e'));
    let frame = renderer.render(&mut ed);
    assert!(frame_contains_cursor(&frame), "cursor out: {:?}", frame.cursor);
    let hscroll = ed.windows.find(ed.active_window).unwrap().hscroll;
    assert!(hscroll > 0);
    assert_eq!(frame.cursor, (29, 0));

    ed.handle_key(KeyStroke::ctrl('a'));
    let frame = renderer.render(&mut ed);
    assert_eq!(ed.windows.find(ed.active_window).unwrap().hscroll, 0);
    assert_eq!(frame.cursor, (0, 0));
}

#[test]
fn layout_rows_and_point_positions() {
    // ASCII wrap: width 5, 12 chars -> 3 rows.
    let rows = layout_line_rows("abcdefghijkl", 5, 4, false);
    assert_eq!(rows.len(), 3);
    assert_eq!((rows[0].start_byte, rows[0].end_byte), (0, 5));
    assert_eq!((rows[1].start_byte, rows[1].end_byte), (5, 10));
    assert_eq!((rows[2].start_byte, rows[2].end_byte), (10, 12));

    // Exactly full row and empty line.
    assert_eq!(layout_line_rows("abcde", 5, 4, false).len(), 1);
    let empty = layout_line_rows("", 5, 4, false);
    assert_eq!(empty, vec![cemacs::layout::RowSpan { start_byte: 0, end_byte: 0 }]);

    // Wide UTF-8 chars: each is 2 columns; width 3 packs one per row.
    let wide = "你好";
    let rows = layout_line_rows(wide, 3, 4, false);
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].start_byte, rows[0].end_byte), (0, 3));
    assert_eq!((rows[1].start_byte, rows[1].end_byte), (3, wide.len()));

    // Tabs expand to the next tab stop.
    let rows = layout_line_rows("abcd\tX", 5, 4, false);
    assert_eq!(rows.len(), 2);
    assert_eq!((rows[0].start_byte, rows[0].end_byte), (0, 4));
    assert_eq!((rows[1].start_byte, rows[1].end_byte), (4, 6));

    // Control char has width 2.
    assert_eq!(layout_line_rows("\x01ab", 3, 4, false).len(), 2);

    // Truncate keeps one row spanning the line.
    assert_eq!(layout_line_rows("abcdefghij", 5, 4, true).len(), 1);

    // Point positions inside wrapped row.
    assert_eq!(point_visual_position("abcdefghijkl", 5, 5, 4, false), (1, 0));
    assert_eq!(point_visual_position("abcdefghijkl", 7, 5, 4, false), (1, 2));
    assert_eq!(point_visual_position("abcdefghijkl", 12, 5, 4, false), (2, 2));
}
