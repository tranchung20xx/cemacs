use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};

fn editor_with(content: &str, point: usize, mark: usize) -> Editor {
    let mut ed = Editor::new(80, 24);
    let buf = ed.active_buffer_mut();
    buf.set_content(content);
    buf.point = point;
    buf.set_mark(mark);
    ed
}

fn type_str(ed: &mut Editor, s: &str) {
    for c in s.chars() {
        ed.handle_key(KeyStroke::char(c));
    }
}

#[test]
fn typing_replaces_active_region_and_undo_restores_it() {
    let mut ed = editor_with("hello world", 5, 0);
    ed.handle_key(KeyStroke::char('X'));
    assert_eq!(ed.active_buffer().text.to_string(), "X world");
    assert_eq!(ed.active_buffer().point, 1);
    assert!(!ed.active_buffer().mark_active);

    ed.handle_key(KeyStroke::ctrl('/'));
    assert_eq!(ed.active_buffer().text.to_string(), "hello world");
    assert_eq!(ed.active_buffer().point, 5);
}

#[test]
fn backspace_deletes_active_region_in_both_orientations() {
    let mut ed = editor_with("abcdef", 4, 1);
    ed.handle_key(KeyStroke::new(false, false, false, Key::Backspace));
    assert_eq!(ed.active_buffer().text.to_string(), "aef");
    assert_eq!(ed.active_buffer().point, 1);
    assert!(!ed.active_buffer().mark_active);

    let mut ed = editor_with("abcdef", 1, 4);
    ed.handle_key(KeyStroke::new(false, false, false, Key::Backspace));
    assert_eq!(ed.active_buffer().text.to_string(), "aef");
    assert_eq!(ed.active_buffer().point, 1);
}

#[test]
fn delete_char_deletes_whole_active_region() {
    let mut ed = editor_with("abcdef", 3, 0);
    ed.handle_key(KeyStroke::ctrl('d'));
    assert_eq!(ed.active_buffer().text.to_string(), "def");
    assert_eq!(ed.active_buffer().point, 0);

    let mut ed = editor_with("abcdef", 0, 3);
    ed.handle_key(KeyStroke::new(false, false, false, Key::Delete));
    assert_eq!(ed.active_buffer().text.to_string(), "def");
    assert_eq!(ed.active_buffer().point, 0);
}

#[test]
fn newline_replaces_active_region() {
    let mut ed = editor_with("hello world", 5, 0);
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert_eq!(ed.active_buffer().text.to_string(), "\n world");
    assert_eq!(ed.active_buffer().point, 1);
    assert!(!ed.active_buffer().mark_active);
}

#[test]
fn kill_line_kills_active_region_to_kill_ring() {
    let mut ed = editor_with("hello world", 5, 0);
    ed.handle_key(KeyStroke::ctrl('k'));
    assert_eq!(ed.active_buffer().text.to_string(), " world");
    assert_eq!(ed.active_buffer().point, 0);
    assert_eq!(ed.kill_ring.current(), Some("hello"));

    ed.handle_key(KeyStroke::ctrl('y'));
    assert_eq!(ed.active_buffer().text.to_string(), "hello world");
}

#[test]
fn yank_replaces_active_region() {
    let mut ed = editor_with("one", 0, 0);
    ed.kill_ring.push("two", false, false);
    ed.active_buffer_mut().set_content("abcdef");
    ed.active_buffer_mut().point = 2;
    ed.active_buffer_mut().set_mark(4);

    ed.handle_key(KeyStroke::ctrl('y'));
    assert_eq!(ed.active_buffer().text.to_string(), "abtwoef");
}

#[test]
fn mode_can_be_toggled_off_via_mx() {
    let mut ed = Editor::new(80, 24);
    assert!(ed.delete_selection_mode);

    ed.handle_key(KeyStroke::meta('x'));
    type_str(&mut ed, "delete-selection-mode");
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert!(!ed.delete_selection_mode);

    let buf = ed.active_buffer_mut();
    buf.set_content("hello world");
    buf.point = 5;
    buf.set_mark(0);

    ed.handle_key(KeyStroke::char('Z'));
    assert_eq!(ed.active_buffer().text.to_string(), "helloZ world");
    assert!(!ed.active_buffer().mark_active);
}

#[test]
fn read_only_buffer_ignores_selection_deletion() {
    let mut ed = editor_with("hello world", 5, 0);
    ed.active_buffer_mut().read_only = true;

    ed.handle_key(KeyStroke::char('X'));
    ed.handle_key(KeyStroke::new(false, false, false, Key::Backspace));
    assert_eq!(ed.active_buffer().text.to_string(), "hello world");
    assert_eq!(ed.active_buffer().point, 5);
}

#[test]
fn empty_region_falls_through_to_normal_delete() {
    let mut ed = editor_with("abc", 1, 1);
    ed.handle_key(KeyStroke::new(false, false, false, Key::Backspace));
    assert_eq!(ed.active_buffer().text.to_string(), "bc");
    assert_eq!(ed.active_buffer().point, 0);
}
