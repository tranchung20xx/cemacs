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

    assert!(ed.check_external_change());
    assert_eq!(ed.active_buffer().text.to_string(), "two!");
    assert!(!ed.active_buffer().modified);
    assert!(
        ed.echo_msg
            .as_deref()
            .is_some_and(|m| m.contains("changed on disk"))
    );

    // C-f is only used to check point movement here; the reload already happened.
    ed.handle_key(KeyStroke::ctrl('f'));
    assert_eq!(ed.active_buffer().point, 1);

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

    assert!(ed.check_external_change());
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

    assert!(ed.check_external_change());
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

    assert!(ed.check_external_change());
    assert_eq!(ed.active_buffer().text.to_string(), "one");
    assert_eq!(ed.echo_msg.as_deref(), Some("File deleted on disk"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn keypress_alone_does_not_poll_external_changes() {
    let dir = temp_dir("no_key_poll");
    let path = dir.join("a.txt");
    fs::write(&path, "one").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_file(&path).unwrap();

    thread::sleep(Duration::from_millis(20));
    fs::write(&path, "disk").unwrap();

    // A keypress must not reload the buffer or warn about disk changes.
    ed.handle_key(KeyStroke::ctrl('f'));
    assert_eq!(ed.active_buffer().text.to_string(), "one");
    assert!(!ed.active_buffer().modified);
    assert!(!ed.active_buffer().disk_conflict);
    assert!(ed.echo_msg.is_none());

    // The idle-loop poll is what detects the change.
    assert!(ed.check_external_change());
    assert_eq!(ed.active_buffer().text.to_string(), "disk");
    assert!(!ed.active_buffer().modified);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn external_change_check_covers_non_active_file_buffers() {
    let dir = temp_dir("non_active");
    let a = dir.join("a.txt");
    let b = dir.join("b.txt");
    fs::write(&a, "one").unwrap();
    fs::write(&b, "bee").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_file(&a).unwrap();
    ed.open_file(&b).unwrap();
    assert_eq!(ed.active_buffer().name, "b.txt");

    thread::sleep(Duration::from_millis(20));
    fs::write(&a, "two!").unwrap();

    assert!(ed.check_external_change());
    let a_buf = ed.buffers.iter().find(|buf| buf.name == "a.txt").unwrap();
    assert_eq!(a_buf.text.to_string(), "two!");
    assert!(!a_buf.modified);
    assert_eq!(ed.active_buffer().name, "b.txt");
    assert_eq!(ed.active_buffer().text.to_string(), "bee");

    let _ = fs::remove_dir_all(&dir);
}
