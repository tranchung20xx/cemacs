use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::dired::{remove_entry_trash, trash_dir_from, trash_entry_in};
use cemacs::editor::Editor;
use cemacs::keymap::KeyStroke;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_trash_{label}_{}_{}",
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
            ed.handle_key(KeyStroke::new(false, false, false, cemacs::keymap::Key::Enter));
        } else {
            ed.handle_key(KeyStroke::char(c));
        }
    }
}

fn point_at_dired_name(ed: &mut Editor, name: &str) {
    let text = ed.active_buffer().text.to_string();
    let line = text
        .lines()
        .position(|l| l.ends_with(name) || l.contains(&format!(" {name}")))
        .unwrap();
    let start = ed.active_buffer().text.line_start(line);
    let col = text
        .lines()
        .nth(line)
        .unwrap()
        .find(name)
        .unwrap_or(0);
    ed.active_buffer_mut().point = start + col;
}

#[test]
fn trash_dir_resolution_honors_xdg_and_home() {
    use std::ffi::OsStr;
    assert_eq!(
        trash_dir_from(Some(OsStr::new("/tmp/xdg")), Some(OsStr::new("/home/u"))),
        Some(PathBuf::from("/tmp/xdg/Trash"))
    );
    assert_eq!(
        trash_dir_from(None, Some(OsStr::new("/home/u"))),
        Some(PathBuf::from("/home/u/.local/share/Trash"))
    );
    assert_eq!(trash_dir_from(None, None), None);
}

#[test]
fn trash_entry_moves_file_and_writes_trashinfo() {
    let dir = temp_dir("file");
    let trash = temp_dir("root_file");
    let file = dir.join("a b.txt");
    fs::write(&file, "hello").unwrap();

    let dst = trash_entry_in(&file, &trash).unwrap();
    assert!(!file.exists());
    assert_eq!(dst, trash.join("files").join("a b.txt"));
    assert_eq!(fs::read_to_string(&dst).unwrap(), "hello");

    let info = fs::read_to_string(trash.join("info").join("a b.txt.trashinfo")).unwrap();
    assert!(info.starts_with("[Trash Info]\n"));
    let encoded = file.display().to_string().replace(' ', "%20");
    assert!(info.contains(&format!("Path={encoded}\n")), "info: {info}");
    assert!(info.contains("\nDeletionDate="));
    assert!(info.contains('T'));

    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&trash);
}

#[test]
fn trash_entry_handles_directories_and_name_collisions() {
    let dir = temp_dir("collision");
    let trash = temp_dir("root_collision");
    fs::create_dir_all(trash.join("files")).unwrap();
    fs::write(trash.join("files").join("item.txt"), "old").unwrap();

    let f1 = dir.join("item.txt");
    fs::write(&f1, "new").unwrap();
    let dst = trash_entry_in(&f1, &trash).unwrap();
    assert_eq!(dst, trash.join("files").join("item.txt.1"));
    assert_eq!(fs::read_to_string(&dst).unwrap(), "new");
    assert_eq!(
        fs::read_to_string(trash.join("files").join("item.txt")).unwrap(),
        "old"
    );
    assert!(trash.join("info").join("item.txt.1.trashinfo").is_file());

    let sub = dir.join("subdir");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("inner.txt"), "inner").unwrap();
    let dst_dir = trash_entry_in(&sub, &trash).unwrap();
    assert_eq!(dst_dir, trash.join("files").join("subdir"));
    assert_eq!(
        fs::read_to_string(dst_dir.join("inner.txt")).unwrap(),
        "inner"
    );

    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&trash);
}

#[test]
fn remove_entry_trash_falls_back_when_trash_unavailable() {
    let dir = temp_dir("fallback");
    let file = dir.join("gone.txt");
    fs::write(&file, "x").unwrap();
    // A file where the trash root directory should be makes create_dir_all fail.
    let bad_root = dir.join("not_a_dir");
    fs::write(&bad_root, "blocker").unwrap();

    remove_entry_trash(&file, false, Some(&bad_root)).unwrap();
    assert!(!file.exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dired_delete_through_editor_moves_to_trash_override() {
    let dir = temp_dir("editor");
    let trash = temp_dir("editor_root");
    fs::write(dir.join("a.txt"), "aaa").unwrap();
    fs::write(dir.join("b.txt"), "bbb").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.trash_dir_override = Some(trash.clone());
    ed.open_directory(&dir).unwrap();

    point_at_dired_name(&mut ed, "a.txt");
    ed.handle_key(KeyStroke::char('d'));
    ed.handle_key(KeyStroke::char('x'));
    type_str(&mut ed, "yes\n");

    assert!(!dir.join("a.txt").exists());
    assert!(dir.join("b.txt").exists());
    assert_eq!(
        fs::read_to_string(trash.join("files").join("a.txt")).unwrap(),
        "aaa"
    );
    assert!(trash.join("info").join("a.txt.trashinfo").is_file());

    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&trash);
}
