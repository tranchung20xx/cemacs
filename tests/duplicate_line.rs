use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};

fn editor_with(content: &str, point: usize) -> Editor {
    let mut ed = Editor::new(80, 24);
    let buf = ed.active_buffer_mut();
    buf.set_content(content);
    buf.point = point;
    ed
}

fn type_str(ed: &mut Editor, s: &str) {
    for c in s.chars() {
        if c == '\n' {
            ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
        } else {
            ed.handle_key(KeyStroke::char(c));
        }
    }
}

#[test]
fn duplicates_middle_line_below_and_moves_point_to_copy() {
    // "one\ntwo\nthree\n": line "two" starts at byte 4; point at "two" + 1 = 5.
    let mut ed = editor_with("one\ntwo\nthree\n", 5);
    ed.handle_key(KeyStroke::ctrl(','));

    assert_eq!(
        ed.active_buffer().text.to_string(),
        "one\ntwo\ntwo\nthree\n"
    );
    // Copy starts at byte 8, same column offset 1 -> byte 9 ("w" of copied "two").
    assert_eq!(ed.active_buffer().point, 9);
}

#[test]
fn duplicates_last_line_without_trailing_newline() {
    let mut ed = editor_with("one\ntwo", 6);
    ed.handle_key(KeyStroke::ctrl(','));

    assert_eq!(ed.active_buffer().text.to_string(), "one\ntwo\ntwo");
    // Copy starts at byte 8, offset 2 -> byte 10 (end of copied line).
    assert_eq!(ed.active_buffer().point, 10);
}

#[test]
fn duplicates_final_empty_line() {
    let mut ed = editor_with("abc\n", 4);
    ed.handle_key(KeyStroke::ctrl(','));

    assert_eq!(ed.active_buffer().text.to_string(), "abc\n\n");
    assert_eq!(ed.active_buffer().point, 5);
}

#[test]
fn preserves_utf8_column() {
    // "é" is 2 bytes; line 2 "héllo" starts at byte 2; point after "é" at byte 5.
    let mut ed = editor_with("a\nhéllo\nz\n", 5);
    ed.handle_key(KeyStroke::ctrl(','));

    assert_eq!(ed.active_buffer().text.to_string(), "a\nhéllo\nhéllo\nz\n");
    let pt = ed.active_buffer().point;
    let before = ed.active_buffer().text.slice_to_string(0, pt);
    let last_line = before.rsplit('\n').next().unwrap();
    assert_eq!(last_line, "hé");
}

#[test]
fn mx_duplicate_line_works() {
    let mut ed = editor_with("abc\n", 1);
    ed.handle_key(KeyStroke::meta('x'));
    type_str(&mut ed, "duplicate-line\n");
    assert_eq!(ed.active_buffer().text.to_string(), "abc\nabc\n");
    assert_eq!(ed.active_buffer().point, 5);
}

#[test]
fn read_only_buffer_is_unchanged() {
    let mut ed = editor_with("abc\n", 1);
    ed.active_buffer_mut().read_only = true;
    ed.handle_key(KeyStroke::ctrl(','));
    assert_eq!(ed.active_buffer().text.to_string(), "abc\n");
    assert_eq!(ed.active_buffer().point, 1);
}

#[test]
fn undo_restores_text_and_point() {
    let mut ed = editor_with("one\ntwo\nthree\n", 5);
    ed.handle_key(KeyStroke::ctrl(','));
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "one\ntwo\ntwo\nthree\n"
    );
    ed.handle_key(KeyStroke::ctrl('/'));
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "one\ntwo\nthree\n"
    );
    assert_eq!(ed.active_buffer().point, 5);
}

#[test]
fn prefix_arg_repeats_duplication() {
    let mut ed = editor_with("x\ny\n", 0);
    ed.handle_key(KeyStroke::ctrl('u'));
    ed.handle_key(KeyStroke::char('2'));
    ed.handle_key(KeyStroke::ctrl(','));
    assert_eq!(ed.active_buffer().text.to_string(), "x\nx\nx\ny\n");
    assert_eq!(ed.active_buffer().point, 4);
}
