use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};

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
fn basic_editing_kill_and_yank() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("");

    type_str(&mut ed, "alpha beta\ngamma");
    assert_eq!(ed.active_buffer().text.to_string(), "alpha beta\ngamma");

    // Go to beginning of buffer, kill first line + newline, yank at end.
    ed.handle_key(KeyStroke::meta('<'));
    ed.handle_key(KeyStroke::ctrl('k'));
    ed.handle_key(KeyStroke::ctrl('k'));
    assert_eq!(ed.active_buffer().text.to_string(), "gamma");

    ed.handle_key(KeyStroke::meta('>'));
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    ed.handle_key(KeyStroke::ctrl('y'));
    assert_eq!(ed.active_buffer().text.to_string(), "gamma\nalpha beta\n");
}

#[test]
fn universal_argument_repeats_insert_and_motion() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("");

    // C-u 5 * inserts "*****"
    ed.handle_key(KeyStroke::ctrl('u'));
    ed.handle_key(KeyStroke::char('5'));
    ed.handle_key(KeyStroke::char('*'));
    assert_eq!(ed.active_buffer().text.to_string(), "*****");

    // M-3 C-b moves back 3 chars
    ed.handle_key(KeyStroke::meta('3'));
    ed.handle_key(KeyStroke::ctrl('b'));
    assert_eq!(ed.active_buffer().point, 2);
}

#[test]
fn split_switch_and_delete_windows() {
    let mut ed = Editor::new(80, 24);
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char('3'));
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char('2'));

    let mut ids = Vec::new();
    ed.windows.collect_ids(&mut ids);
    assert_eq!(ids.len(), 3);

    let first = ed.active_window;
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char('o'));
    assert_ne!(ed.active_window, first);

    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char('1'));
    ids.clear();
    ed.windows.collect_ids(&mut ids);
    assert_eq!(ids.len(), 1);
}

#[test]
fn isearch_forward_and_abort_restores_point() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("one two three two four");
    ed.active_buffer_mut().point = 0;

    // C-s "two" -> lands after first "two" (byte 7)
    ed.handle_key(KeyStroke::ctrl('s'));
    type_str(&mut ed, "two");
    assert_eq!(ed.active_buffer().point, 7);

    // C-s again -> lands after second "two" (byte 17)
    ed.handle_key(KeyStroke::ctrl('s'));
    assert_eq!(ed.active_buffer().point, 17);

    // C-g aborts and restores origin point 0
    ed.handle_key(KeyStroke::ctrl('g'));
    assert_eq!(ed.active_buffer().point, 0);
}

#[test]
fn esc_prefix_maps_to_meta_x_command() {
    let mut ed = Editor::new(80, 24);
    assert!(ed.show_line_numbers);

    // ESC then x opens M-x minibuffer
    ed.handle_key(KeyStroke::new(false, false, false, Key::Esc));
    ed.handle_key(KeyStroke::char('x'));
    type_str(&mut ed, "display-line-numbers-mode\n");
    assert!(!ed.show_line_numbers);
}

#[test]
fn keyboard_macro_record_and_replay() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("");

    // C-x ( type "hi " C-x )
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char('('));
    type_str(&mut ed, "hi ");
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char(')'));

    // C-x e replays twice more
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char('e'));
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char('e'));
    assert_eq!(ed.active_buffer().text.to_string(), "hi hi hi ");
}

#[test]
fn open_edit_save_file_roundtrip() {
    let dir = std::env::temp_dir().join(format!("cemacs_test_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("note.rs");
    std::fs::write(&path, "fn main() {}\n").unwrap();

    let mut ed = Editor::new(80, 24);
    ed.open_file(&path).unwrap();
    assert_eq!(ed.active_buffer().text.to_string(), "fn main() {}\n");

    type_str(&mut ed, "// top\n");
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('s'));

    let saved = std::fs::read_to_string(&path).unwrap();
    assert_eq!(saved, "// top\nfn main() {}");
    assert!(!ed.active_buffer().modified);

    let _ = std::fs::remove_dir_all(&dir);
}
