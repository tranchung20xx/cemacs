use cemacs::display::{Cell, Color, Frame, Renderer};
use cemacs::editor::Editor;
use cemacs::terminal::AnsiBackend;

fn cell(ch: char, fg: Color, bg: Color) -> Cell {
    Cell {
        ch,
        width: 1,
        fg,
        bg,
        bold: false,
        reverse: false,
        underline: false,
    }
}

fn frame_with(text: &str, cursor: (u16, u16)) -> Frame {
    let width = 4u16;
    let height = 1u16;
    let fg = Color::rgb(0xff, 0xff, 0xff);
    let bg = Color::rgb(0, 0, 0);
    let mut cells = vec![cell(' ', fg, bg); width as usize * height as usize];
    for (i, ch) in text.chars().enumerate() {
        cells[i] = cell(ch, fg, bg);
    }
    Frame {
        width,
        height,
        cells,
        cursor,
        cursor_visible: true,
    }
}

#[test]
fn ansi_backend_emits_full_frame_then_skips_unchanged_cells() {
    let mut backend = AnsiBackend::new(Vec::<u8>::new());
    let f = frame_with("ab", (0, 0));
    backend.present(&f).unwrap();
    let first = String::from_utf8_lossy(backend.out()).into_owned();
    assert!(first.contains("\x1b[?2026h"));
    assert!(first.contains("\x1b[38;2;255;255;255m"));
    assert!(first.contains("\x1b[48;2;0;0;0m"));
    assert!(first.contains('a'));
    assert!(first.contains("ab"));
    assert!(first.contains("\x1b[1;1H"));

    let len_before = backend.out().len();
    backend.present(&f).unwrap();
    let second = String::from_utf8_lossy(&backend.out()[len_before..]).into_owned();
    assert!(!second.contains('a'));
    assert!(!second.contains('b'));
}

#[test]
fn ansi_backend_emits_only_changed_cell() {
    let mut backend = AnsiBackend::new(Vec::<u8>::new());
    let f = frame_with("ab", (0, 0));
    backend.present(&f).unwrap();

    let mut f2 = f.clone();
    f2.cells[1] = cell('Z', Color::rgb(255, 0, 0), Color::rgb(0, 0, 0));
    let len_before = backend.out().len();
    backend.present(&f2).unwrap();
    let diff = String::from_utf8_lossy(&backend.out()[len_before..]).into_owned();
    assert!(diff.contains('Z'));
    assert!(!diff.contains('a'));
    assert!(diff.contains("\x1b[1;2H"));
    assert!(diff.contains("\x1b[38;2;255;0;0m"));
}

#[test]
fn cursor_visibility_controls_show_sequence_and_always_emits() {
    let mut backend = AnsiBackend::new(Vec::<u8>::new());
    let mut f = frame_with("ab", (0, 0));
    f.cursor_visible = false;
    backend.present(&f).unwrap();
    let first = String::from_utf8_lossy(backend.out()).into_owned();
    assert!(!first.contains("\x1b[?25h"));

    let len_before = backend.out().len();
    f.cursor_visible = true;
    backend.present(&f).unwrap();
    let diff = String::from_utf8_lossy(&backend.out()[len_before..]).into_owned();
    // Cursor is drawn as a themed frame cell, so the hardware cursor stays
    // hidden while positioning is still emitted.
    assert!(!diff.contains("\x1b[?25h"));
    assert!(diff.contains("\x1b[?25l"));
    assert!(diff.contains("\x1b[1;1H"));
    assert!(!diff.contains('a'));
}

#[test]
fn renderer_produces_pure_frame_without_terminal() {
    let mut ed = Editor::new(20, 6);
    ed.show_line_numbers = false;
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("hi");
        buf.point = 2;
    }
    let mut renderer = Renderer::new(20, 6);
    let frame = renderer.render(&mut ed);
    assert_eq!(frame.width, 20);
    assert_eq!(frame.height, 6);
    assert_eq!(frame.cells[0].ch, 'h');
    assert_eq!(frame.cells[1].ch, 'i');
    assert_eq!(frame.cursor, (2, 0));

    // Last row of the window area is the mode line.
    let modeline_y = 4usize;
    let line: String = frame.cells[modeline_y * 20..(modeline_y + 1) * 20]
        .iter()
        .map(|c| c.ch)
        .collect();
    assert!(line.contains("*scratch*"));
}

#[test]
fn underline_is_emitted_and_changes_are_diffed() {
    let mut backend = AnsiBackend::new(Vec::<u8>::new());
    let f = frame_with("ab", (0, 0));
    backend.present(&f).unwrap();
    let first = String::from_utf8_lossy(backend.out()).into_owned();
    assert!(!first.contains("\x1b[4m"));

    let mut f2 = f.clone();
    f2.cells[0].underline = true;
    let len_before = backend.out().len();
    backend.present(&f2).unwrap();
    let diff = String::from_utf8_lossy(&backend.out()[len_before..]).into_owned();
    assert!(diff.contains("\x1b[4m"));
    assert!(diff.contains('a'));
    assert!(!diff.contains('b'));
}

#[test]
fn render_into_reuses_frame_and_matches_render() {
    let mut ed = Editor::new(20, 6);
    ed.show_line_numbers = false;
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("hi");
        buf.point = 2;
    }
    let mut renderer = Renderer::new(20, 6);
    let mut frame = renderer.render(&mut ed);
    renderer.render_into(&mut ed, &mut frame);
    assert_eq!(frame, renderer.render(&mut ed));
    assert_eq!(frame.cells[0].ch, 'h');
    assert_eq!(frame.cells[1].ch, 'i');

    {
        let buf = ed.active_buffer_mut();
        buf.set_content("yo");
        buf.point = 2;
    }
    renderer.render_into(&mut ed, &mut frame);
    assert_eq!(frame, renderer.render(&mut ed));
    assert_eq!(frame.cells[0].ch, 'y');
    assert_eq!(frame.cells[1].ch, 'o');
}
