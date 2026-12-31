use cemacs::display::Renderer;
use cemacs::editor::Editor;
use cemacs::keymap::KeyStroke;

fn long_editor(lines: usize) -> Editor {
    let mut content = String::new();
    for i in 0..lines {
        content.push_str(&format!("{i}\n"));
    }
    let mut ed = Editor::new(80, 10);
    let buf = ed.active_buffer_mut();
    buf.set_content(&content);
    buf.point = 0;
    ed
}

fn window_top_line(ed: &mut Editor) -> usize {
    let top = ed
        .windows
        .find(ed.active_window)
        .map(|w| w.top_pin)
        .map(|pin| ed.active_buffer().pin(pin))
        .unwrap_or(0);
    ed.active_buffer_mut().text.byte_to_line(top)
}

fn point_line(ed: &mut Editor) -> usize {
    let pt = ed.active_buffer().point;
    ed.active_buffer_mut().text.byte_to_line(pt)
}

fn ctrl_n(ed: &mut Editor) {
    ed.handle_key(KeyStroke::ctrl('n'));
}

fn ctrl_p(ed: &mut Editor) {
    ed.handle_key(KeyStroke::ctrl('p'));
}

#[test]
fn moving_past_bottom_edge_recenters_window() {
    let mut ed = long_editor(100);
    // Text height is 8 lines (term height 10 minus mode line and echo row).
    for _ in 0..7 {
        ctrl_n(&mut ed);
    }
    assert_eq!(point_line(&mut ed), 7);
    assert_eq!(window_top_line(&mut ed), 0);

    // Next line moves point off the bottom edge (line 8) -> recenter at 8 - 4.
    ctrl_n(&mut ed);
    assert_eq!(point_line(&mut ed), 8);
    assert_eq!(window_top_line(&mut ed), 4);

    // Moving further recenters again whenever point leaves the window.
    for _ in 0..4 {
        ctrl_n(&mut ed);
    }
    assert_eq!(point_line(&mut ed), 12);
    assert_eq!(window_top_line(&mut ed), 8);

    for _ in 0..4 {
        ctrl_n(&mut ed);
    }
    assert_eq!(point_line(&mut ed), 16);
    assert_eq!(window_top_line(&mut ed), 12);
}

#[test]
fn moving_past_top_edge_recenters_and_clamps_at_line_zero() {
    let mut ed = long_editor(100);
    for _ in 0..12 {
        ctrl_n(&mut ed);
    }
    assert_eq!(point_line(&mut ed), 12);
    assert_eq!(window_top_line(&mut ed), 8);

    for _ in 0..5 {
        ctrl_p(&mut ed);
    }
    assert_eq!(point_line(&mut ed), 7);
    assert_eq!(window_top_line(&mut ed), 3); // 7 - 8/2

    for _ in 0..5 {
        ctrl_p(&mut ed);
    }
    assert_eq!(point_line(&mut ed), 2);
    assert_eq!(window_top_line(&mut ed), 0); // clamped at buffer start
}

#[test]
fn page_scroll_and_recenter_commands_still_work() {
    let mut ed = long_editor(100);
    ed.handle_key(KeyStroke::ctrl('v'));
    assert_eq!(point_line(&mut ed), 6);
    assert_eq!(window_top_line(&mut ed), 6);

    ed.handle_key(KeyStroke::meta('v'));
    assert_eq!(point_line(&mut ed), 0);
    assert_eq!(window_top_line(&mut ed), 0);

    // C-l cycles center -> top -> bottom around point.
    for _ in 0..6 {
        ctrl_n(&mut ed);
    }
    assert_eq!(point_line(&mut ed), 6);
    ed.handle_key(KeyStroke::ctrl('l'));
    assert_eq!(window_top_line(&mut ed), 2); // 6 - 4 centered
    ed.handle_key(KeyStroke::ctrl('l'));
    assert_eq!(window_top_line(&mut ed), 6); // point at top
}

#[test]
fn rendered_frame_starts_at_centered_top_line() {
    let mut ed = long_editor(100);
    for _ in 0..8 {
        ctrl_n(&mut ed);
    }
    assert_eq!(window_top_line(&mut ed), 4);
    assert_eq!(point_line(&mut ed), 8);
    ed.show_line_numbers = false;

    let mut renderer = Renderer::new(80, 10);
    let frame = renderer.render(&mut ed);
    // Row 0 shows line 4, point row (8 - 4 = 4) shows line 8.
    assert_eq!(frame.cells[0].ch, '4');
    assert_eq!(frame.cells[4 * 80].ch, '8');
}
