use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::editor::Editor;
use cemacs::keymap::KeyStroke;
use cemacs::minibuffer::MinibufferMode;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_ffap_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn ctrl_x_ctrl_d_opens_file_at_point_and_location() {
    let dir = temp_dir("open");
    let notes = dir.join("notes.txt");
    let other = dir.join("other.txt");
    fs::write(&notes, "aaa\nbbb\nccc\n").unwrap();
    fs::write(&other, "see notes.txt:2:2").unwrap();

    let mut ed = Editor::new(80, 24);
    ed.open_file(&other).unwrap();
    let text = "see notes.txt:2:2";
    let col = text.find("notes").unwrap() + 2;
    {
        let buf = ed.active_buffer_mut();
        buf.set_content(text);
        buf.point = col;
    }

    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('d'));

    let mini = ed.minibuffer.as_ref().expect("ffap prompt opens");
    assert_eq!(mini.mode, MinibufferMode::FindFileAtPoint);
    assert_eq!(mini.prompt, "Find file: ");
    assert_eq!(mini.value(), "notes.txt:2:2");

    ed.handle_key(KeyStroke::new(false, false, false, cemacs::keymap::Key::Enter));
    assert!(ed.minibuffer.is_none());
    assert_eq!(ed.active_buffer().name, "notes.txt");
    // Line 2 (index 1) starts at byte 4; column 2 (index 1) is byte 5.
    assert_eq!(ed.active_buffer().point, 5);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ctrl_x_ctrl_d_without_target_opens_find_file_prompt() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("   ");
    ed.active_buffer_mut().point = 1; // on whitespace: no token at point

    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('d'));

    let mini = ed.minibuffer.as_ref().expect("find-file prompt opens");
    assert_eq!(mini.mode, MinibufferMode::FindFile);
    assert_eq!(mini.prompt, "Find file: ");
}

#[test]
fn ctrl_x_ctrl_d_on_missing_path_opens_new_file_buffer() {
    let dir = temp_dir("newfile");
    let missing = dir.join("definitely_missing_cemacs_ffap.rs");

    let mut ed = Editor::new(80, 24);
    let text = missing.display().to_string();
    ed.active_buffer_mut().set_content(&text);
    ed.active_buffer_mut().point = text.len() / 2;

    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('d'));

    let mini = ed.minibuffer.as_ref().expect("ffap prompt opens");
    assert_eq!(mini.mode, MinibufferMode::FindFileAtPoint);
    assert_eq!(mini.value(), text);

    ed.handle_key(KeyStroke::new(false, false, false, cemacs::keymap::Key::Enter));

    // Like find-file on a new path: a new-file buffer, point at 0.
    assert_eq!(ed.active_buffer().name, "definitely_missing_cemacs_ffap.rs");
    assert_eq!(
        ed.active_buffer().path.as_deref(),
        Some(missing.as_path())
    );
    assert_eq!(ed.active_buffer().point, 0);
    assert!(!ed.active_buffer().modified);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ctrl_x_ctrl_d_prefilled_target_can_be_edited_before_ret() {
    let dir = temp_dir("edit");
    let alpha = dir.join("alpha.txt");
    let beta = dir.join("beta.txt");
    fs::write(&alpha, "alpha\n").unwrap();
    fs::write(&beta, "beta\n").unwrap();

    let mut ed = Editor::new(80, 24);
    ed.open_file(&alpha).unwrap();
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("see beta.txt");
        buf.point = "see be".len();
    }

    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('d'));
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "beta.txt");

    // Editing the prefilled value: replace "beta" with "alpha" by selecting
    // all and typing a new name.
    ed.handle_key(KeyStroke::ctrl('a'));
    ed.handle_key(KeyStroke::ctrl('k'));
    for c in "alpha.txt".chars() {
        ed.handle_key(KeyStroke::char(c));
    }
    ed.handle_key(KeyStroke::new(false, false, false, cemacs::keymap::Key::Enter));

    assert_eq!(ed.active_buffer().path.as_deref(), Some(alpha.as_path()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ctrl_x_ctrl_d_prefills_url_in_prompt() {
    let mut ed = Editor::new(80, 24);
    let text = "visit https://example.com/a?b=1";
    ed.active_buffer_mut().set_content(text);
    ed.active_buffer_mut().point = 10;

    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('d'));

    let mini = ed.minibuffer.as_ref().expect("ffap prompt opens");
    assert_eq!(mini.mode, MinibufferMode::FindFileAtPoint);
    assert_eq!(mini.value(), "https://example.com/a?b=1");
}
