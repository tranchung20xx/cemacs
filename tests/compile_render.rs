use std::path::PathBuf;

use cemacs::compile::{CompilationState, parse_diagnostic_line};
use cemacs::display::Renderer;
use cemacs::editor::Editor;
use cemacs::modes::ModeId;

#[test]
fn compilation_lines_are_colored_and_locations_underlined() {
    let lines = [
        "src/main.rs:12:5: error: bad",
        "foo.c:3:2: warning: unused",
        "lib.rs:1:1: note: info",
        "after",
    ];
    let content = lines.join("\n");
    let dir = PathBuf::from("/proj");
    let mut state = CompilationState::new("build".into(), dir.clone());
    for (idx, line) in lines.iter().enumerate() {
        if let Some(err) = parse_diagnostic_line(line, idx, &dir) {
            state.errors.push(err);
        }
    }

    let mut ed = Editor::new(50, 10);
    ed.show_line_numbers = false;
    let id = ed.get_or_create_special_buffer("*compilation*", ModeId::Compilation, &content);
    ed.switch_active_window_to_buffer(id);
    ed.compilation = Some(state);
    let end = {
        let buf = ed.active_buffer_mut();
        let end = buf.text.line_start(3);
        buf.point = end;
        end
    };
    let _ = end;

    let mut renderer = Renderer::new(50, 10);
    let frame = renderer.render(&mut ed);
    let theme = ed.theme;
    let cell = |x: usize, y: usize| frame.cells[y * 50 + x];

    assert_eq!(cell(0, 0).fg, theme.error_fg);
    assert!(cell(0, 0).underline);
    assert!(cell(15, 0).underline); // last char of src/main.rs:12:5
    assert!(!cell(16, 0).underline);

    assert_eq!(cell(0, 1).fg, theme.warning_fg);
    assert!(cell(8, 1).underline);
    assert!(!cell(9, 1).underline);
    assert_eq!(cell(9, 1).fg, theme.fg);

    assert_eq!(cell(0, 2).fg, theme.note_fg);
    assert!(cell(9, 2).underline);
    assert!(!cell(10, 2).underline);
    assert_eq!(cell(10, 2).fg, theme.fg);
    assert_eq!(cell(18, 0).fg, theme.fg);

    assert_eq!(cell(1, 3).fg, theme.fg);
    assert!(!cell(1, 3).underline);
}
