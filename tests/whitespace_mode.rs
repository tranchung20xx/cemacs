use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::display::Renderer;
use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_ws_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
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
fn whitespace_mode_renders_dots_and_arrows() {
    let mut ed = Editor::new(30, 6);
    ed.show_line_numbers = false;
    ed.active_buffer_mut().set_content("a b\tc\n");
    ed.active_buffer_mut().point = 0;
    ed.whitespace_mode = true;

    let mut renderer = Renderer::new(30, 6);
    let frame = renderer.render(&mut ed);
    assert_eq!(frame.cells[0].ch, 'a');
    assert_eq!(frame.cells[1].ch, '·');
    assert_eq!(frame.cells[2].ch, 'b');
    assert_eq!(frame.cells[3].ch, '»');
    assert_eq!(frame.cells[4].ch, 'c');

    let mut ed = Editor::new(30, 6);
    ed.show_line_numbers = false;
    ed.whitespace_mode = false;
    ed.active_buffer_mut().set_content("a b\tc\n");
    let frame = renderer.render(&mut ed);
    assert_eq!(frame.cells[1].ch, ' ');
    assert_eq!(frame.cells[3].ch, ' ');
}

#[test]
fn save_trims_trailing_whitespace_when_mode_enabled() {
    let dir = temp_dir("save");
    let path = dir.join("f.txt");
    fs::write(&path, "a  \n\tb\t\nc\n").unwrap();

    let mut ed = Editor::new(80, 24);
    ed.open_file(&path).unwrap();
    ed.whitespace_mode = true;

    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('s'));

    assert_eq!(ed.active_buffer().text.to_string(), "a\n\tb\nc");
    assert_eq!(fs::read_to_string(&path).unwrap(), "a\n\tb\nc");
    assert!(!ed.active_buffer().modified);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn delete_trailing_whitespace_command_and_toggle() {
    let mut ed = Editor::new(80, 24);
    assert!(ed.whitespace_mode);
    ed.active_buffer_mut().set_content("x  \ny\t\nz\n");

    ed.handle_key(KeyStroke::meta('x'));
    type_str(&mut ed, "delete-trailing-whitespace\n");
    assert_eq!(ed.active_buffer().text.to_string(), "x\ny\nz");
    assert_eq!(
        ed.echo_msg.as_deref(),
        Some("Deleted 4 trailing whitespace char(s)")
    );

    ed.handle_key(KeyStroke::meta('x'));
    type_str(&mut ed, "whitespace-mode\n");
    assert!(!ed.whitespace_mode);
}

#[test]
fn delete_trailing_whitespace_also_removes_trailing_blank_lines() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("a  \n\n  \n\t\n");
    let removed = ed.active_buffer_mut().delete_trailing_whitespace();
    assert_eq!(ed.active_buffer().text.to_string(), "a");
    assert_eq!(removed, 9);

    // One undo restores both spaces/tabs and removed blank lines.
    ed.handle_key(KeyStroke::ctrl('/'));
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "a  \n\n  \n\t\n"
    );
}

#[test]
fn delete_trailing_whitespace_removes_all_trailing_newlines() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("a  \n  b  ");
    ed.active_buffer_mut().delete_trailing_whitespace();
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "a\n  b"
    );

    ed.active_buffer_mut().set_content("\n\n");
    ed.active_buffer_mut().delete_trailing_whitespace();
    assert_eq!(ed.active_buffer().text.to_string(), "");
}

#[test]
fn save_removes_trailing_blank_lines_by_default() {
    let dir = temp_dir("save_blank");
    let path = dir.join("f.txt");
    fs::write(&path, "a  \n\n  \n\t\n").unwrap();

    let mut ed = Editor::new(80, 24);
    // Whitespace cleanup (including trailing blank lines) is on by default.
    assert!(ed.whitespace_mode);
    ed.open_file(&path).unwrap();
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('s'));

    assert_eq!(fs::read_to_string(&path).unwrap(), "a");
    assert_eq!(ed.active_buffer().text.to_string(), "a");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn buffer_without_final_newline_has_no_extra_virtual_row() {
    let mut ed = Editor::new(20, 6);
    ed.show_line_numbers = false;
    ed.active_buffer_mut().set_content("a");
    ed.active_buffer_mut().point = 1;
    let mut renderer = Renderer::new(20, 6);

    let frame = renderer.render(&mut ed);
    assert_eq!(frame.cursor, (1, 0));

    ed.handle_key(KeyStroke::new(false, false, false, Key::Down));
    assert_eq!(ed.active_buffer().point, 1);
    let frame = renderer.render(&mut ed);
    assert_eq!(frame.cursor, (1, 0));
}

#[test]
fn trailing_whitespace_kept_without_mode() {
    let dir = temp_dir("nomode");
    let path = dir.join("f.txt");
    fs::write(&path, "a  \n").unwrap();

    let mut ed = Editor::new(80, 24);
    ed.whitespace_mode = false;
    ed.open_file(&path).unwrap();
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('s'));
    assert_eq!(fs::read_to_string(&path).unwrap(), "a  \n");

    let _ = fs::remove_dir_all(&dir);
}
