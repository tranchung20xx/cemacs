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
