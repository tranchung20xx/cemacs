use cemacs::editor::Editor;
use cemacs::keymap::KeyStroke;

fn editor_with(content: &str, point: usize) -> Editor {
    let mut ed = Editor::new(80, 24);
    let buf = ed.active_buffer_mut();
    buf.set_content(content);
    buf.point = point;
    ed
}

#[test]
fn marks_balanced_sexp_and_repeats_extend() {
    let mut ed = editor_with("(foo (bar)) baz \"str\" next", 0);
    ed.handle_key(KeyStroke::ctrl_meta(' '));

    let buf = ed.active_buffer();
    assert_eq!(buf.mark, Some(0));
    assert_eq!(buf.point, 11);
    assert!(buf.mark_active);

    // Repeating extends point over the next sexp, keeping mark.
    ed.handle_key(KeyStroke::ctrl_meta(' '));
    let buf = ed.active_buffer();
    assert_eq!(buf.mark, Some(0));
    assert_eq!(buf.point, 15);
    assert!(buf.mark_active);
}

#[test]
fn marks_bare_word_and_string() {
    let mut ed = editor_with("abc def", 0);
    ed.handle_key(KeyStroke::ctrl_meta(' '));
    assert_eq!(ed.active_buffer().mark, Some(0));
    assert_eq!(ed.active_buffer().point, 3);

    let mut ed = editor_with("\"hello world\" x", 0);
    ed.handle_key(KeyStroke::ctrl_meta(' '));
    assert_eq!(ed.active_buffer().mark, Some(0));
    assert_eq!(ed.active_buffer().point, 13);
}

#[test]
fn marks_from_mid_buffer_without_existing_region() {
    let mut ed = editor_with("abc def", 4);
    ed.handle_key(KeyStroke::ctrl_meta(' '));
    assert_eq!(ed.active_buffer().mark, Some(4));
    assert_eq!(ed.active_buffer().point, 7);
}

#[test]
fn ctrl_meta_f_and_b_move_across_nested_sexps_strings_and_atoms() {
    use cemacs::editor::PrefixArg;
    use cemacs::keymap::CommandId;

    let text = "(foo (bar)) baz \"a \\\"q\\\" b\" next";
    let mut ed = editor_with(text, 0);

    // Forward over the nested list, then the atom, then the string.
    ed.handle_key(KeyStroke::ctrl_meta('f'));
    let after_list = text.find(" baz").unwrap();
    assert_eq!(ed.active_buffer().point, after_list);
    ed.handle_key(KeyStroke::ctrl_meta('f'));
    let after_atom = text.find(" \"a").unwrap();
    assert_eq!(ed.active_buffer().point, after_atom);
    ed.handle_key(KeyStroke::ctrl_meta('f'));
    let after_string = text.find(" next").unwrap();
    assert_eq!(ed.active_buffer().point, after_string);

    // Backward over the string (escaped quotes included), atom, and list.
    ed.handle_key(KeyStroke::ctrl_meta('b'));
    let string_start = text.find('"').unwrap();
    assert_eq!(ed.active_buffer().point, string_start);
    ed.handle_key(KeyStroke::ctrl_meta('b'));
    assert_eq!(ed.active_buffer().point, text.find("baz").unwrap());
    ed.handle_key(KeyStroke::ctrl_meta('b'));
    assert_eq!(ed.active_buffer().point, 0);

    // Negative prefix reverses direction.
    ed.execute_command(CommandId::BackwardSexp, Some(PrefixArg::Numeric(-1)));
    assert_eq!(ed.active_buffer().point, after_list);
}
