use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::editor::Editor;
use cemacs::keymap::KeyStroke;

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
fn ctrl_x_ctrl_g_opens_file_at_point_and_location() {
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
    ed.handle_key(KeyStroke::ctrl('g'));

    assert_eq!(ed.active_buffer().name, "notes.txt");
    // Line 2 (index 1) starts at byte 4; column 2 (index 1) is byte 5.
    assert_eq!(ed.active_buffer().point, 5);

    let _ = fs::remove_dir_all(&dir);
}
