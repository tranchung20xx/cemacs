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

fn setup_selection(ed: &mut Editor, text: &str, point: usize, mark: usize) {
    let buf = ed.active_buffer_mut();
    buf.set_content(text);
    buf.point = point;
    buf.set_mark(mark);
}

#[test]
fn active_region_moves_down_and_back_up_as_block() {
    let mut ed = Editor::new(80, 24);
    setup_selection(&mut ed, "aaa\nbbb\nccc\nddd\n", 10, 1);

    press(&mut ed, KeyStroke::meta('n'));
    assert_eq!(ed.active_buffer().text.to_string(), "ddd\naaa\nbbb\nccc\n");
    assert_eq!(ed.active_buffer().point, 14);
    assert_eq!(ed.active_buffer().mark, Some(5));
    assert!(ed.active_buffer().mark_active);

    press(&mut ed, KeyStroke::meta('p'));
    assert_eq!(ed.active_buffer().text.to_string(), "aaa\nbbb\nccc\nddd\n");
    assert_eq!(ed.active_buffer().point, 10);
    assert_eq!(ed.active_buffer().mark, Some(1));
    assert!(ed.active_buffer().mark_active);
}

#[test]
fn partial_line_region_moves_whole_lines_preserving_offsets() {
    let mut ed = Editor::new(80, 24);
    setup_selection(&mut ed, "alpha\nbeta\ngamma\ndelta\n", 9, 2);

    press(&mut ed, KeyStroke::meta('n'));
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "gamma\nalpha\nbeta\ndelta\n"
    );
    assert_eq!(ed.active_buffer().point, 15);
    assert_eq!(ed.active_buffer().mark, Some(8));
    assert!(ed.active_buffer().mark_active);
}

#[test]
fn region_ending_at_line_start_excludes_that_line_and_keeps_boundary() {
    let mut ed = Editor::new(80, 24);
    setup_selection(&mut ed, "aaa\nbbb\nccc\n", 8, 0);

    press(&mut ed, KeyStroke::meta('n'));
    assert_eq!(ed.active_buffer().text.to_string(), "ccc\naaa\nbbb\n");
    assert_eq!(ed.active_buffer().point, 12);
    assert_eq!(ed.active_buffer().mark, Some(4));
    assert!(ed.active_buffer().mark_active);
}

#[test]
fn reverse_point_mark_orientation_moves_region_as_block() {
    let mut ed = Editor::new(80, 24);
    setup_selection(&mut ed, "aaa\nbbb\nccc\n", 0, 8);

    press(&mut ed, KeyStroke::meta('n'));
    assert_eq!(ed.active_buffer().text.to_string(), "ccc\naaa\nbbb\n");
    assert_eq!(ed.active_buffer().point, 4);
    assert_eq!(ed.active_buffer().mark, Some(12));
    assert!(ed.active_buffer().mark_active);
}

#[test]
fn active_mark_within_single_line_moves_with_line() {
    let mut ed = Editor::new(80, 24);
    setup_selection(&mut ed, "one\ntwo\nthree\n", 7, 5);

    press(&mut ed, KeyStroke::meta('n'));
    assert_eq!(ed.active_buffer().text.to_string(), "one\nthree\ntwo\n");
    assert_eq!(ed.active_buffer().point, 13);
    assert_eq!(ed.active_buffer().mark, Some(11));
    assert!(ed.active_buffer().mark_active);
}

#[test]
fn region_move_respects_prefix_count_and_clamps_at_boundaries() {
    use cemacs::editor::PrefixArg;
    use cemacs::keymap::CommandId;

    let mut ed = Editor::new(80, 24);
    setup_selection(&mut ed, "l0\nl1\nl2\nl3\nl4\n", 8, 3);

    ed.execute_command(CommandId::MoveLineDown, Some(PrefixArg::Numeric(10)));
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "l0\nl3\nl4\nl1\nl2\n"
    );
    assert_eq!(ed.active_buffer().point, 14);
    assert_eq!(ed.active_buffer().mark, Some(9));
    assert!(ed.active_buffer().mark_active);

    ed.execute_command(CommandId::MoveLineUp, Some(PrefixArg::Numeric(10)));
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "l1\nl2\nl0\nl3\nl4\n"
    );
    assert_eq!(ed.active_buffer().point, 5);
    assert_eq!(ed.active_buffer().mark, Some(0));
    assert!(ed.active_buffer().mark_active);

    ed.execute_command(CommandId::MoveLineUp, Some(PrefixArg::Numeric(5)));
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "l1\nl2\nl0\nl3\nl4\n"
    );
    assert_eq!(ed.active_buffer().point, 5);
    assert_eq!(ed.active_buffer().mark, Some(0));
}

#[test]
fn no_trailing_newline_region_move_and_undo_redo_restore_selection() {
    let mut ed = Editor::new(80, 24);
    setup_selection(&mut ed, "one\ntwo\nthree", 6, 1);

    press(&mut ed, KeyStroke::meta('n'));
    assert_eq!(ed.active_buffer().text.to_string(), "three\none\ntwo");
    assert_eq!(ed.active_buffer().point, 12);
    assert_eq!(ed.active_buffer().mark, Some(7));
    assert!(ed.active_buffer().mark_active);

    press(&mut ed, KeyStroke::meta('n'));
    assert_eq!(ed.active_buffer().text.to_string(), "three\none\ntwo");
    assert_eq!(ed.active_buffer().point, 12);
    assert_eq!(ed.active_buffer().mark, Some(7));

    press(&mut ed, KeyStroke::ctrl('/'));
    assert_eq!(ed.active_buffer().text.to_string(), "one\ntwo\nthree");
    assert_eq!(ed.active_buffer().point, 6);
    assert_eq!(ed.active_buffer().mark, Some(1));
    assert!(ed.active_buffer().mark_active);

    press(&mut ed, KeyStroke::ctrl('?'));
    assert_eq!(ed.active_buffer().text.to_string(), "three\none\ntwo");
    assert_eq!(ed.active_buffer().point, 12);
    assert_eq!(ed.active_buffer().mark, Some(7));
    assert!(ed.active_buffer().mark_active);

    press(&mut ed, KeyStroke::ctrl('/'));
    assert_eq!(ed.active_buffer().text.to_string(), "one\ntwo\nthree");
    assert_eq!(ed.active_buffer().point, 6);
    assert_eq!(ed.active_buffer().mark, Some(1));
    assert!(ed.active_buffer().mark_active);
}
