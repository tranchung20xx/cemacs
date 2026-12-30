use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::display::Renderer;
use cemacs::editor::Editor;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_dslash_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn dired_shows_and_highlights_trailing_slash_for_directories() {
    let dir = temp_dir("render");
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::write(dir.join("file.txt"), "x").unwrap();

    let mut ed = Editor::new(100, 20);
    ed.show_line_numbers = false;
    ed.open_directory(&dir).unwrap();
    let text = ed.active_buffer().text.to_string();
    assert!(text.lines().nth(1).unwrap().ends_with(" ./"));
    assert!(text.lines().nth(2).unwrap().ends_with(" ../"));
    let sub_line_idx = text
        .lines()
        .position(|l| l.ends_with(" sub/"))
        .expect("directory entry with slash");
    let sub_len = text.lines().nth(sub_line_idx).unwrap().len();

    let mut renderer = Renderer::new(100, 20);
    let frame = renderer.render(&mut ed);
    let cell = frame.cells[sub_line_idx * 100 + (sub_len - 1)];
    assert_eq!(cell.ch, '/');
    assert_eq!(cell.fg, ed.theme.dir_fg);

    let _ = fs::remove_dir_all(&dir);
}
