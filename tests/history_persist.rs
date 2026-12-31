use std::ffi::OsStr;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};
use cemacs::minibuffer::{History, MinibufferMode, history_file_path_from};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_hist_{label}_{}_{}",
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
fn roundtrip_multiple_modes_and_special_chars() {
    let dir = temp_dir("roundtrip");
    let path = dir.join("sub").join("history");
    let mut h = History::default();
    h.push(MinibufferMode::ExecuteExtended, "display-line-numbers-mode".into());
    h.push(MinibufferMode::ExecuteExtended, "revert-buffer".into());
    h.push(MinibufferMode::GotoLine, "42".into());
    h.push(MinibufferMode::FindFile, "weird\tvalue\\with\nnewline".into());

    h.save_to(&path).unwrap();
    let loaded = History::load_from(&path).unwrap();
    assert_eq!(
        loaded.get(MinibufferMode::ExecuteExtended),
        &["display-line-numbers-mode", "revert-buffer"]
    );
    assert_eq!(loaded.get(MinibufferMode::GotoLine), &["42"]);
    assert_eq!(
        loaded.get(MinibufferMode::FindFile),
        &["weird\tvalue\\with\nnewline"]
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn missing_and_malformed_file_handling() {
    let dir = temp_dir("malformed");
    let missing = dir.join("nope");
    assert!(History::load_from(&missing).unwrap().get(MinibufferMode::ExecuteExtended).is_empty());

    let path = dir.join("history");
    fs::write(
        &path,
        "garbage line\n\tempty-mode\nunknown-mode\tx\nexecute-extended\tgood\n\n",
    )
    .unwrap();
    let loaded = History::load_from(&path).unwrap();
    assert_eq!(
        loaded.get(MinibufferMode::ExecuteExtended),
        &["good"]
    );
    assert!(loaded.get(MinibufferMode::FindFile).is_empty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn cap_and_dedup_after_load() {
    let dir = temp_dir("cap");
    let path = dir.join("history");
    let mut contents = String::new();
    for i in 0..105 {
        contents.push_str(&format!("goto-line\t{i}\n"));
    }
    contents.push_str("goto-line\t104\n");
    fs::write(&path, contents).unwrap();
    let loaded = History::load_from(&path).unwrap();
    let list = loaded.get(MinibufferMode::GotoLine);
    assert_eq!(list.len(), 100);
    assert_eq!(list.last().unwrap(), "104");
    assert_eq!(list.first().unwrap(), "5");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn mx_submission_persists_and_reloads_into_minibuffer_history() {
    let dir = temp_dir("mx");
    let path = dir.join("history");

    let mut ed = Editor::new(100, 30);
    ed.load_history_from(&path);
    ed.handle_key(KeyStroke::meta('x'));
    type_str(&mut ed, "display-line-numbers-mode\n");
    assert!(!ed.show_line_numbers);

    let saved = fs::read_to_string(&path).unwrap();
    assert!(
        saved.contains("execute-extended\tdisplay-line-numbers-mode"),
        "saved: {saved:?}"
    );

    let mut fresh = Editor::new(100, 30);
    fresh.load_history_from(&path);
    assert_eq!(
        fresh.history.get(MinibufferMode::ExecuteExtended),
        &["display-line-numbers-mode"]
    );
    fresh.handle_key(KeyStroke::meta('x'));
    fresh.handle_key(KeyStroke::meta('p'));
    assert_eq!(
        fresh.minibuffer.as_ref().unwrap().value(),
        "display-line-numbers-mode"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn ctrl_j_submission_persists_literal_value() {
    let dir = temp_dir("ctrl_j");
    let path = dir.join("history");

    let mut ed = Editor::new(100, 30);
    ed.load_history_from(&path);
    ed.handle_key(KeyStroke::meta('x'));
    type_str(&mut ed, "display-line-numbers-mode");
    ed.handle_key(KeyStroke::ctrl('j'));
    assert!(!ed.show_line_numbers);

    let saved = fs::read_to_string(&path).unwrap();
    assert!(saved.contains("execute-extended\tdisplay-line-numbers-mode"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn config_path_resolution() {
    let xdg = history_file_path_from(
        Some(OsStr::new("/tmp/xdg")),
        Some(OsStr::new("/home/u")),
        None,
    )
    .unwrap();
    assert_eq!(xdg, PathBuf::from("/tmp/xdg/cemacs/history"));

    let home = history_file_path_from(None, Some(OsStr::new("/home/u")), None).unwrap();
    assert_eq!(home, PathBuf::from("/home/u/.config/cemacs/history"));

    assert!(history_file_path_from(None, None, None).is_none());
}

#[test]
fn mx_candidates_include_recent_history_first() {
    let mut ed = Editor::new(100, 30);
    assert!(ed.show_line_numbers);

    ed.handle_key(KeyStroke::meta('x'));
    type_str(&mut ed, "display-line-numbers-mode\n");
    assert!(!ed.show_line_numbers);

    // Reopening M-x lists the recently executed command first (deduplicated
    // against the full command list) and RET runs it again.
    ed.handle_key(KeyStroke::meta('x'));
    let mini = ed.minibuffer.as_ref().unwrap();
    assert_eq!(mini.selected().unwrap().value, "display-line-numbers-mode");
    assert_eq!(
        mini.candidates
            .iter()
            .filter(|c| c.value == "display-line-numbers-mode")
            .count(),
        1
    );
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert!(ed.show_line_numbers);
}
