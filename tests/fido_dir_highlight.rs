use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::display::Renderer;
use cemacs::editor::Editor;
use cemacs::minibuffer::MinibufferMode;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_fidodir_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn find_cells(frame: &cemacs::display::Frame, y: usize, needle: &str) -> Option<usize> {
    let w = frame.width as usize;
    let row: String = (0..w)
        .map(|x| frame.cells[y * w + x].ch)
        .collect();
    row.find(needle)
}

#[test]
fn directories_ending_slash_are_highlighted_in_fido_candidates() {
    let dir = temp_dir("multi");
    fs::create_dir_all(dir.join("sub")).unwrap();
    fs::write(dir.join("a.txt"), "hi").unwrap();

    let mut ed = Editor::new(100, 10);
    let initial = format!("{}/", dir.display());
    ed.open_minibuffer(MinibufferMode::FindFile, "Find file: ", &initial);
    assert!(ed.minibuffer.as_ref().unwrap().candidates.len() >= 2);

    let mut renderer = Renderer::new(100, 10);
    let theme = ed.theme;
    let frame = renderer.render(&mut ed);
    let y = 9usize;

    let dir_x = find_cells(&frame, y, "sub/").expect("sub/ candidate rendered");
    let file_x = find_cells(&frame, y, "a.txt").expect("a.txt candidate rendered");
    let dir_fg = frame.cells[y * 100 + dir_x].fg;
    let file_fg = frame.cells[y * 100 + file_x].fg;

    assert_eq!(dir_fg, theme.dir_fg);
    assert_ne!(file_fg, theme.dir_fg);
    assert_ne!(theme.dir_fg, theme.comment_fg);
    assert_ne!(theme.dir_fg, theme.type_fg);

    let dot_x = find_cells(&frame, y, "{.").expect("dot candidate rendered") + 1;
    assert_eq!(frame.cells[y * 100 + dot_x].fg, theme.dir_fg);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn single_dot_candidate_is_highlighted_as_directory() {
    let dir = temp_dir("single");

    let mut ed = Editor::new(100, 10);
    let initial = format!("{}/", dir.display());
    ed.open_minibuffer(MinibufferMode::FindFile, "Find file: ", &initial);
    assert_eq!(ed.minibuffer.as_ref().unwrap().candidates.len(), 1);
    assert_eq!(ed.minibuffer.as_ref().unwrap().candidates[0].display, ".");

    let mut renderer = Renderer::new(100, 10);
    let theme = ed.theme;
    let frame = renderer.render(&mut ed);
    let y = 9usize;
    let x = find_cells(&frame, y, " [.]").expect("single dot candidate rendered") + 2;
    assert_eq!(frame.cells[y * 100 + x].fg, theme.dir_fg);

    let _ = fs::remove_dir_all(&dir);
}
