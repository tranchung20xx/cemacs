use cemacs::editor::Editor;
use cemacs::keymap::{KeyStroke};

fn press(ed: &mut Editor, key: KeyStroke) {
    ed.handle_key(key);
}

#[test]
fn m_n_and_m_p_move_line_keeping_cursor_column() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("aaa\nbbb\nccc\n");
    ed.active_buffer_mut().point = 6; // line 1 ("bbb"), byte col 2

    press(&mut ed, KeyStroke::meta('n'));
    assert_eq!(ed.active_buffer().text.to_string(), "aaa\nccc\nbbb\n");
    assert_eq!(ed.active_buffer().point, 10); // line 2, byte col 2

    // Already last line: no-op.
    press(&mut ed, KeyStroke::meta('n'));
    assert_eq!(ed.active_buffer().point, 10);

    press(&mut ed, KeyStroke::meta('p'));
    assert_eq!(ed.active_buffer().text.to_string(), "aaa\nbbb\nccc\n");
    assert_eq!(ed.active_buffer().point, 6);
}

#[test]
fn move_line_handles_no_trailing_newline_boundaries_and_undo() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("one\ntwo");
    ed.active_buffer_mut().point = 6; // line 1, col 1

    press(&mut ed, KeyStroke::meta('p'));
    assert_eq!(ed.active_buffer().text.to_string(), "two\none");
    assert_eq!(ed.active_buffer().point, 2); // moved to first line, same col

    // First line cannot move up further.
    press(&mut ed, KeyStroke::meta('p'));
    assert_eq!(ed.active_buffer().text.to_string(), "two\none");

    assert!(ed.active_buffer_mut().undo());
    assert_eq!(ed.active_buffer().text.to_string(), "one\ntwo");
    assert_eq!(ed.active_buffer().point, 6);
}
