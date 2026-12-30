use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_ext_{label}_{}_{}",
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
fn unmodified_buffer_reloads_when_file_changes_on_disk() {
    let dir = temp_dir("reload");
    let path = dir.join("a.txt");
    fs::write(&path, "one").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_file(&path).unwrap();

    thread::sleep(Duration::from_millis(20));
    fs::write(&path, "two!").unwrap();

    ed.handle_key(KeyStroke::ctrl('f'));
    assert_eq!(ed.active_buffer().text.to_string(), "two!");
    assert!(!ed.active_buffer().modified);
    assert_eq!(ed.active_buffer().point, 1);
    assert!(
        ed.echo_msg
            .as_deref()
            .is_some_and(|m| m.contains("changed on disk"))
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn modified_buffer_warns_and_revert_command_reloads() {
    let dir = temp_dir("conflict");
    let path = dir.join("a.txt");
    fs::write(&path, "one").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_file(&path).unwrap();
    type_str(&mut ed, "X");
    assert_eq!(ed.active_buffer().text.to_string(), "Xone");

    thread::sleep(Duration::from_millis(20));
    fs::write(&path, "disk").unwrap();

    ed.handle_key(KeyStroke::ctrl('f'));
    assert_eq!(ed.active_buffer().text.to_string(), "Xone");
    assert!(ed.active_buffer().modified);
    assert!(ed.active_buffer().disk_conflict);
    assert!(
        ed.echo_msg
            .as_deref()
            .is_some_and(|m| m.contains("changed on disk"))
    );

    // M-x revert-buffer reloads from disk and clears modified/conflict.
    ed.handle_key(KeyStroke::meta('x'));
    type_str(&mut ed, "revert-buffer\n");
    assert_eq!(ed.active_buffer().text.to_string(), "disk");
    assert!(!ed.active_buffer().modified);
    assert!(!ed.active_buffer().disk_conflict);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn saving_after_external_change_keeps_buffer_content() {
    let dir = temp_dir("save");
    let path = dir.join("a.txt");
    fs::write(&path, "one").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_file(&path).unwrap();
    type_str(&mut ed, "X");

    thread::sleep(Duration::from_millis(20));
    fs::write(&path, "disk").unwrap();

    ed.handle_key(KeyStroke::ctrl('f'));
    assert_eq!(ed.active_buffer().text.to_string(), "Xone");

    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('s'));
    assert_eq!(fs::read_to_string(&path).unwrap(), "Xone");
    assert!(!ed.active_buffer().disk_conflict);

    // File now matches the buffer's recorded mtime, so no reload happens.
    ed.handle_key(KeyStroke::ctrl('f'));
    assert_eq!(ed.active_buffer().text.to_string(), "Xone");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn deleted_file_on_disk_is_reported() {
    let dir = temp_dir("deleted");
    let path = dir.join("a.txt");
    fs::write(&path, "one").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_file(&path).unwrap();
    fs::remove_file(&path).unwrap();

    ed.handle_key(KeyStroke::ctrl('f'));
    assert_eq!(ed.active_buffer().text.to_string(), "one");
    assert_eq!(ed.echo_msg.as_deref(), Some("File deleted on disk"));

    let _ = fs::remove_dir_all(&dir);
}
