use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::display::Renderer;
use cemacs::editor::Editor;
use cemacs::keymap::{CommandId, KeyStroke};
use cemacs::minibuffer::MinibufferMode;
use cemacs::modes::ModeId;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_dired_name_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn dired_buffer_name_ends_with_slash_and_is_highlighted_in_buffer_list() {
    let dir = temp_dir("slash");
    let sub = dir.join("src");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("a.txt"), "hi").unwrap();
    fs::write(dir.join("a.txt"), "hi").unwrap();
    // Short name ("src/") and a long name (the temp dir component).
    let long_base = dir.file_name().unwrap().to_string_lossy().to_string();
    let slashed_names = ["src/".to_string(), format!("{long_base}/")];

    let mut ed = Editor::new(100, 30);
    ed.open_directory(&sub).unwrap();
    assert_eq!(ed.active_buffer().name, "src/");
    assert_eq!(ed.active_buffer().major_mode, ModeId::Dired);
    ed.open_directory(&dir).unwrap();
    assert_eq!(ed.active_buffer().name, slashed_names[1]);

    // Fido switch-buffer offers the slashed names as directory candidates.
    ed.open_minibuffer(MinibufferMode::SwitchBuffer, "Switch to buffer: ", "");
    let mini = ed.minibuffer.as_ref().unwrap();
    for name in &slashed_names {
        assert!(mini.candidates.iter().any(|c| c.display == *name));
    }
    ed.handle_key(KeyStroke::ctrl('g'));

    // The buffer list contains the slashed names...
    ed.execute_command(CommandId::ListBuffers, None);
    let list_text = ed
        .buffers
        .iter()
        .find(|b| b.name == "*Buffer List*")
        .unwrap()
        .text
        .to_string();
    for name in &slashed_names {
        assert!(list_text.contains(name.as_str()));
    }

    // ...and renders both with the Directory face (dir_fg + bold).
    ed.show_line_numbers = false;
    ed.whitespace_mode = false;
    let mut renderer = Renderer::new(100, 30);
    let frame = renderer.render(&mut ed);
    let w = frame.width as usize;
    for slashed in &slashed_names {
        let mut found = false;
        for y in 0..frame.height as usize {
            let mut row = String::new();
            let mut cols = Vec::new();
            for x in 0..w {
                let cell = &frame.cells[y * w + x];
                if cell.width == 0 {
                    continue;
                }
                cols.push(x);
                row.push(cell.ch);
            }
            let chars: Vec<char> = row.chars().collect();
            let nlen = slashed.chars().count();
            if chars.len() > 5 + nlen {
                let name: String = chars[5..5 + nlen].iter().collect();
                if name == *slashed && chars[5 + nlen] == ' ' {
                    let cell = &frame.cells[y * w + cols[5]];
                    assert_eq!(cell.fg, ed.theme.dir_fg, "{slashed} not dir-colored");
                    assert!(cell.bold, "{slashed} not bold");
                    found = true;
                }
            }
        }
        assert!(found, "{slashed} not rendered in buffer list");
    }

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn opening_same_directory_reuses_the_slashed_name_buffer() {
    let dir = temp_dir("reuse");
    fs::write(dir.join("a.txt"), "hi").unwrap();
    let base = dir.file_name().unwrap().to_string_lossy().to_string();

    let mut ed = Editor::new(100, 30);
    ed.open_directory(&dir).unwrap();
    ed.open_file(&dir.join("a.txt")).unwrap();
    ed.open_directory(&dir).unwrap();

    let dired_count = ed
        .buffers
        .iter()
        .filter(|b| b.name == format!("{base}/"))
        .count();
    assert_eq!(dired_count, 1, "reopening reuses the existing dired buffer");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dired_directory_entries_do_not_include_trailing_slash() {
    let dir = temp_dir("entries");
    fs::create_dir_all(dir.join("src")).unwrap();
    fs::write(dir.join("file.txt"), "hi").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_directory(&dir).unwrap();
    let text = ed.active_buffer().text.to_string();
    let src_line = text.lines().find(|l| l.contains("src")).unwrap();
    assert!(src_line.ends_with(" src"), "dir entry should have no slash: {src_line:?}");
    assert!(!src_line.ends_with("src/"));

    let _ = fs::remove_dir_all(&dir);
}
