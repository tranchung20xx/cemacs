use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::editor::Editor;
use cemacs::fd::{FD_FIND_ARGS, list_files};
use cemacs::keymap::{CommandId, Key, KeyStroke};
use cemacs::minibuffer::MinibufferMode;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_fd_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn fd_available() -> bool {
    Command::new("fd")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn type_str(ed: &mut Editor, s: &str) {
    for c in s.chars() {
        ed.handle_key(KeyStroke::char(c));
    }
}

fn press_m_g_f(ed: &mut Editor) {
    ed.handle_key(KeyStroke::meta('g'));
    ed.handle_key(KeyStroke::char('f'));
}

#[test]
fn fd_find_uses_expected_args_and_command_exists() {
    assert_eq!(
        FD_FIND_ARGS,
        &[
            "--type",
            "f",
            "--unrestricted",
            "--exclude",
            ".git",
            "--color",
            "never",
            "--strip-cwd-prefix",
        ]
    );
    assert!(cemacs::keymap::command_by_name("fd-find").is_some());
    assert_eq!(
        cemacs::keymap::command_by_name("fd-find").unwrap().id,
        CommandId::FdFind
    );
}

#[test]
fn list_files_includes_hidden_and_ignored_but_excludes_git() {
    if !fd_available() {
        return;
    }
    let dir = temp_dir("list");
    fs::create_dir_all(dir.join(".git")).unwrap();
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::write(dir.join(".git/config"), "x").unwrap();
    fs::write(dir.join(".hidden.txt"), "h").unwrap();
    fs::write(dir.join(".gitignore"), "ignored.txt\n").unwrap();
    fs::write(dir.join("ignored.txt"), "i").unwrap();
    fs::write(dir.join("top.txt"), "t").unwrap();
    fs::write(dir.join("sub/deep.txt"), "d").unwrap();

    let files = list_files(&dir).unwrap();
    assert!(files.contains(&".hidden.txt".to_string()));
    assert!(files.contains(&"ignored.txt".to_string()));
    assert!(files.contains(&"sub/deep.txt".to_string()));
    assert!(files.contains(&"top.txt".to_string()));
    assert!(!files.iter().any(|f| f.starts_with(".git/") || f == ".git"));
    assert!(files.iter().all(|f| !f.starts_with("./")));
    let mut sorted = files.clone();
    sorted.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
    assert_eq!(files, sorted);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn fd_find_filters_in_focused_directory_and_opens_with_fido_keys() {
    if !fd_available() {
        return;
    }
    let dir = temp_dir("flow");
    let sub = dir.join("sub");
    fs::create_dir_all(sub.join("nested")).unwrap();
    fs::write(sub.join("a.txt"), "a").unwrap();
    fs::write(sub.join("inside.txt"), "inside").unwrap();
    fs::write(sub.join("nested/b.txt"), "bbb").unwrap();
    fs::write(dir.join("outside.txt"), "out").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_file(&sub.join("inside.txt")).unwrap();

    press_m_g_f(&mut ed);
    let mini = ed.minibuffer.as_ref().expect("fd-find prompt");
    assert_eq!(mini.mode, MinibufferMode::FdFind);
    assert_eq!(mini.prompt, "Find file (fd): ");
    assert_eq!(
        mini.candidates
            .iter()
            .map(|c| c.value.as_str())
            .collect::<Vec<_>>(),
        vec!["a.txt", "inside.txt", "nested/b.txt"]
    );
    assert!(mini.candidates.iter().all(|c| !c.value.contains("outside")));

    // Flex filtering + Tab completion + RET opens the chosen relative path.
    type_str(&mut ed, "b");
    assert_eq!(
        ed.minibuffer.as_ref().unwrap().selected().unwrap().value,
        "nested/b.txt"
    );
    ed.handle_key(KeyStroke::new(false, false, false, Key::Tab));
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "nested/b.txt");
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert_eq!(ed.active_buffer().name, "b.txt");
    assert_eq!(
        ed.active_buffer().path.as_deref(),
        Some(sub.join("nested/b.txt").as_path())
    );

    // Typed literal path (not in the fd list) opens a new-file buffer
    // relative to the now-focused nested directory.
    press_m_g_f(&mut ed);
    type_str(&mut ed, "newfile.txt");
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert_eq!(ed.active_buffer().name, "newfile.txt");
    assert_eq!(
        ed.active_buffer().path.as_deref(),
        Some(sub.join("nested/newfile.txt").as_path())
    );

    // C-g cancels without changing buffers.
    let before = ed.active_buffer_id();
    press_m_g_f(&mut ed);
    ed.handle_key(KeyStroke::ctrl('g'));
    assert!(ed.minibuffer.is_none());
    assert_eq!(ed.active_buffer_id(), before);

    let _ = fs::remove_dir_all(&dir);
}
