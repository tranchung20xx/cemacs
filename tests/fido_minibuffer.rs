mod common;
use common::type_str;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::buffer::Buffer;
use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};
use cemacs::minibuffer::{MinibufferMode, flex_score};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("cemacs_fido_{label}_{}_{}", std::process::id(), n));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn flex_score_ranking() {
    let exact = flex_score("dired", "dired").unwrap();
    let prefix = flex_score("dired", "dired-jump").unwrap();
    let substr = flex_score("dired", "wdired-finish-edit").unwrap();
    let flex = flex_score("dj", "dired-jump").unwrap();
    assert!(exact > prefix);
    assert!(prefix > substr);
    assert!(substr > flex);
    assert!(flex_score("zzz", "dired-jump").is_none());
}

#[test]
fn flex_score_optimal_alignment_and_boundaries() {
    // Greedy matching picks the later boundary `a` and then fails; the valid
    // alignment is a(0), a(3), b(5).
    assert!(flex_score("aab", "a xa b a").is_some());

    // Case-insensitive, ordered subsequence across path separators.
    assert!(flex_score("SRCMN", "src/main.rs").is_some());
    assert!(flex_score("f-m", "find-file-minibuffer").is_some());
    assert!(flex_score("env", ".env").is_some());
    assert!(flex_score("abc", "acb").is_none());
    assert!(flex_score("aaaa", "aaa").is_none());

    // Tighter contiguous alignments outrank scattered ones.
    let tight = flex_score("abc", "abc").unwrap();
    let loose = flex_score("abc", "a-b-c").unwrap();
    assert!(tight > loose);
    let earlier = flex_score("ab", "ab----").unwrap();
    let later = flex_score("ab", "xxab--").unwrap();
    assert!(earlier > later);
}

#[test]
fn mx_flex_completion_and_rotation() {
    let mut ed = Editor::new(100, 30);
    assert!(ed.show_line_numbers);

    ed.handle_key(KeyStroke::meta('x'));
    type_str(&mut ed, "dln");
    let mini = ed.minibuffer.as_ref().unwrap();
    assert_eq!(mini.selected().unwrap().value, "display-line-numbers-mode");

    // Pressing RET accepts the highlighted flex match.
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert!(!ed.show_line_numbers);

    // Rotation with C-s / C-r wraps across candidates.
    ed.handle_key(KeyStroke::meta('x'));
    type_str(&mut ed, "dired");
    let first = ed.minibuffer.as_ref().unwrap().selected().unwrap().value.clone();
    ed.handle_key(KeyStroke::ctrl('s'));
    let second = ed.minibuffer.as_ref().unwrap().selected().unwrap().value.clone();
    assert_ne!(first, second);
    ed.handle_key(KeyStroke::ctrl('r'));
    assert_eq!(ed.minibuffer.as_ref().unwrap().selected().unwrap().value, first);
    ed.handle_key(KeyStroke::ctrl('g'));
}

#[test]
fn switch_buffer_and_ctrl_j_literal() {
    let mut ed = Editor::new(100, 30);
    let id = ed.alloc_buffer_id();
    ed.buffers.push(Buffer::new(id, "alpha-buf"));

    // C-x b opens with candidates immediately, deprioritizing current buffer (*scratch*).
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char('b'));
    let first = ed.minibuffer.as_ref().unwrap().selected().unwrap().value.clone();
    assert_eq!(first, "alpha-buf");

    // Type "al" (flex-matches "alpha-buf"), but exit literally with C-j to create "al".
    type_str(&mut ed, "al");
    assert_eq!(ed.minibuffer.as_ref().unwrap().selected().unwrap().value, "alpha-buf");
    ed.handle_key(KeyStroke::ctrl('j'));
    assert_eq!(ed.active_buffer().name, "al");
}

#[test]
fn path_completion_tab_drill_and_backward_updir() {
    let dir = temp_dir("path");
    let sub = dir.join("sub");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("notes.txt"), "hi").unwrap();

    let mut ed = Editor::new(100, 30);
    let initial = format!("{}/", dir.display());
    ed.open_minibuffer(MinibufferMode::FindFile, "Find file: ", &initial);

    // The current directory (".") is selected by default.
    assert_eq!(ed.minibuffer.as_ref().unwrap().selected().unwrap().display, ".");

    // Filter to sub/, then TAB drills into it and shows notes.txt alongside ".".
    type_str(&mut ed, "sub");
    let mini = ed.minibuffer.as_ref().unwrap();
    assert_eq!(mini.selected().unwrap().display, "sub/");

    ed.handle_key(KeyStroke::new(false, false, false, Key::Tab));
    let mini = ed.minibuffer.as_ref().unwrap();
    assert!(mini.value().ends_with("sub/"));
    assert!(mini.candidates.iter().any(|c| c.display == "notes.txt"));
    assert!(mini.candidates.iter().any(|c| c.display == "."));

    // M-DEL pops up one directory segment (backward-updir).
    ed.handle_key(KeyStroke::new(false, true, false, Key::Backspace));
    let mini = ed.minibuffer.as_ref().unwrap();
    assert_eq!(mini.value(), initial);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn history_backed_minibuffer_shows_candidates() {
    let mut ed = Editor::new(100, 30);
    ed.history.push(MinibufferMode::GotoLine, "42".to_string());
    ed.history.push(MinibufferMode::GotoLine, "108".to_string());

    ed.open_minibuffer(MinibufferMode::GotoLine, "Goto line: ", "");
    let mini = ed.minibuffer.as_ref().unwrap();
    assert_eq!(mini.candidates.len(), 2);
    assert_eq!(mini.selected().unwrap().value, "108");
}

#[test]
fn find_file_ret_drills_dir_and_backspace_deletes_segment() {
    let dir = temp_dir("ret_bs");
    let sub = dir.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let note = sub.join("notes.txt");
    fs::write(&note, "hello").unwrap();

    let mut ed = Editor::new(100, 30);
    let initial = format!("{}/", dir.display());
    ed.open_minibuffer(MinibufferMode::FindFile, "Find file: ", &initial);

    // Filter to and RET on directory candidate `sub/` to drill into it.
    type_str(&mut ed, "sub");
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    let mini = ed.minibuffer.as_ref().unwrap();
    assert_eq!(mini.value(), format!("{}/sub/", dir.display()));
    assert!(mini.candidates.iter().any(|c| c.display == "notes.txt"));

    // Filter to notes.txt, TAB completes it, then Backspace deletes whole
    // segment back to sub/, then dir/.
    type_str(&mut ed, "notes");
    ed.handle_key(KeyStroke::new(false, false, false, Key::Tab));
    assert_eq!(
        ed.minibuffer.as_ref().unwrap().value(),
        format!("{}/sub/notes.txt", dir.display())
    );
    ed.handle_key(KeyStroke::new(false, false, false, Key::Backspace));
    assert_eq!(
        ed.minibuffer.as_ref().unwrap().value(),
        format!("{}/sub/", dir.display())
    );
    ed.handle_key(KeyStroke::new(false, false, false, Key::Backspace));
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), initial);

    // Mid-typing a non-existent partial typo deletes only one character.
    type_str(&mut ed, "zz");
    ed.handle_key(KeyStroke::new(false, false, false, Key::Backspace));
    assert_eq!(
        ed.minibuffer.as_ref().unwrap().value(),
        format!("{initial}z")
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn find_file_dot_candidate_opens_current_directory_in_dired() {
    let dir = temp_dir("dot");
    fs::write(dir.join("a.txt"), "hi").unwrap();

    let mut ed = Editor::new(100, 30);
    let initial = format!("{}/", dir.display());
    ed.open_minibuffer(MinibufferMode::FindFile, "Find file: ", &initial);

    let mini = ed.minibuffer.as_ref().unwrap();
    assert_eq!(mini.candidates[0].display, ".");
    assert_eq!(mini.candidates[0].value, format!("{}/.", dir.display()));

    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert!(ed.minibuffer.is_none());
    assert_eq!(ed.active_buffer().major_mode, cemacs::modes::ModeId::Dired);
    let dired_dir = ed
        .active_buffer()
        .dired
        .as_ref()
        .unwrap()
        .dir
        .clone();
    assert_eq!(dired_dir, fs::canonicalize(&dir).unwrap());

    // Empty/relative input yields the relative "." value.
    let cands = cemacs::minibuffer::complete_path_fido("", &dir, true, true);
    assert_eq!(cands[0].display, ".");
    assert_eq!(cands[0].value, ".");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn non_find_file_path_completion_omits_dot_candidate() {
    let dir = temp_dir("write");
    fs::write(dir.join("a.txt"), "hi").unwrap();

    let mut ed = Editor::new(100, 30);
    let initial = format!("{}/", dir.display());
    ed.open_minibuffer(MinibufferMode::WriteFile, "Write file: ", &initial);
    assert!(
        ed.minibuffer
            .as_ref()
            .unwrap()
            .candidates
            .iter()
            .all(|c| c.display != ".")
    );
    assert_eq!(
        ed.minibuffer.as_ref().unwrap().selected().unwrap().display,
        "a.txt"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dired_path_prompts_include_dot_candidate() {
    let dir = temp_dir("dired_dot");
    fs::write(dir.join("a.txt"), "hi").unwrap();
    let initial = format!("{}/", dir.display());

    for mode in [
        MinibufferMode::DiredDir,
        MinibufferMode::DiredRename,
        MinibufferMode::DiredCopy,
    ] {
        let mut ed = Editor::new(100, 30);
        ed.open_minibuffer(mode, "Destination: ", &initial);
        let mini = ed.minibuffer.as_ref().unwrap();
        assert_eq!(mini.candidates[0].display, ".");
        assert_eq!(mini.candidates[0].value, format!("{}/.", dir.display()));
    }

    // Create-directory prompt is for a new name, not selecting a directory.
    let mut ed = Editor::new(100, 30);
    ed.open_minibuffer(MinibufferMode::DiredCreateDir, "Create directory: ", &initial);
    assert!(
        ed.minibuffer
            .as_ref()
            .unwrap()
            .candidates
            .iter()
            .all(|c| c.display != ".")
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn path_prompts_always_show_hidden_entries_and_flex_selects_them() {
    let dir = temp_dir("hidden");
    fs::write(dir.join(".hidden"), "h").unwrap();
    fs::write(dir.join(".env"), "E=1").unwrap();
    fs::create_dir_all(dir.join(".config")).unwrap();
    fs::write(dir.join("visible.txt"), "v").unwrap();
    let initial = format!("{}/", dir.display());

    for mode in [
        MinibufferMode::FindFile,
        MinibufferMode::WriteFile,
        MinibufferMode::InsertFile,
        MinibufferMode::DiredDir,
        MinibufferMode::DiredCreateDir,
        MinibufferMode::DiredRename,
        MinibufferMode::DiredCopy,
    ] {
        let mut ed = Editor::new(100, 30);
        ed.open_minibuffer(mode, "Path: ", &initial);
        let displays: Vec<String> = ed
            .minibuffer
            .as_ref()
            .unwrap()
            .candidates
            .iter()
            .map(|c| c.display.clone())
            .collect();
        for expected in [".hidden", ".env", ".config/", "visible.txt"] {
            assert!(
                displays.iter().any(|d| d == expected),
                "mode {mode:?} missing {expected}: {displays:?}"
            );
        }
    }

    // Typing a query without a leading dot still flex-matches a dotfile, and
    // RET opens the selected hidden file.
    let mut ed = Editor::new(100, 30);
    ed.open_minibuffer(MinibufferMode::FindFile, "Find file: ", &initial);
    type_str(&mut ed, "env");
    assert_eq!(
        ed.minibuffer.as_ref().unwrap().selected().unwrap().display,
        ".env"
    );
    ed.handle_key(KeyStroke::new(false, false, false, Key::Tab));
    assert!(ed.minibuffer.as_ref().unwrap().value().ends_with(".env"));
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert!(ed.minibuffer.is_none());
    assert_eq!(ed.active_buffer().name, ".env");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn hidden_files_still_hidden_in_in_buffer_completion() {
    let dir = temp_dir("hidden_completion");
    fs::write(dir.join(".hidden"), "h").unwrap();
    let cands = cemacs::minibuffer::complete_path_fido("", &dir, false, false);
    assert!(cands.iter().all(|c| c.display != ".hidden"));
    let cands = cemacs::minibuffer::complete_path_fido("", &dir, false, true);
    assert!(cands.iter().any(|c| c.display == ".hidden"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn compile_prompt_has_no_fido_candidates_but_keeps_history_keys() {
    let mut ed = Editor::new(80, 24);
    ed.history
        .push(MinibufferMode::CompileCommand, "make".to_string());
    ed.history
        .push(MinibufferMode::CompileCommand, "cargo test".to_string());
    ed.open_minibuffer(
        MinibufferMode::CompileCommand,
        "Compile command: ",
        "cargo build",
    );

    assert!(ed.minibuffer.as_ref().unwrap().candidates.is_empty());
    type_str(&mut ed, "x");
    assert!(ed.minibuffer.as_ref().unwrap().candidates.is_empty());

    ed.handle_key(KeyStroke::meta('p'));
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "cargo test");
    ed.handle_key(KeyStroke::meta('p'));
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "make");
    ed.handle_key(KeyStroke::meta('n'));
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "cargo test");
    ed.handle_key(KeyStroke::meta('n'));
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "cargo buildx");
    assert!(ed.minibuffer.as_ref().unwrap().candidates.is_empty());
}

#[test]
fn query_replace_prompts_have_no_fido_candidates_but_keep_history_keys() {
    for mode in [
        MinibufferMode::QueryReplaceSearch,
        MinibufferMode::QueryReplaceWith,
    ] {
        let mut ed = Editor::new(80, 24);
        ed.history.push(mode, "foo".to_string());
        ed.history.push(mode, "bar".to_string());
        ed.open_minibuffer(mode, "Query replace: ", "f");

        assert!(ed.minibuffer.as_ref().unwrap().candidates.is_empty());
        type_str(&mut ed, "x");
        assert!(ed.minibuffer.as_ref().unwrap().candidates.is_empty());

        ed.handle_key(KeyStroke::meta('p'));
        assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "bar");
        ed.handle_key(KeyStroke::meta('p'));
        assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "foo");
        ed.handle_key(KeyStroke::meta('n'));
        assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "bar");
        assert!(ed.minibuffer.as_ref().unwrap().candidates.is_empty());
    }
}

#[test]
fn switch_buffer_candidates_use_mru_previous_first_current_last() {
    let mut ed = Editor::new(100, 30);
    let ids: Vec<_> = ["alpha", "beta", "gamma"]
        .into_iter()
        .map(|name| {
            let id = ed.alloc_buffer_id();
            ed.buffers.push(Buffer::new(id, name));
            id
        })
        .collect();
    ed.switch_active_window_to_buffer(ids[0]);
    ed.switch_active_window_to_buffer(ids[1]);
    ed.switch_active_window_to_buffer(ids[2]);

    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char('b'));
    let names: Vec<String> = ed
        .minibuffer
        .as_ref()
        .unwrap()
        .candidates
        .iter()
        .map(|c| c.display.clone())
        .collect();
    assert_eq!(names, vec!["beta", "alpha", "*scratch*", "gamma"]);

    ed.handle_key(KeyStroke::ctrl('g'));
    ed.switch_active_window_to_buffer(ids[1]);
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char('b'));
    let names: Vec<String> = ed
        .minibuffer
        .as_ref()
        .unwrap()
        .candidates
        .iter()
        .map(|c| c.display.clone())
        .collect();
    assert_eq!(names, vec!["gamma", "alpha", "*scratch*", "beta"]);
}

#[test]
fn minibuffer_word_movement_and_kill_yank() {
    let mut ed = Editor::new(100, 30);
    ed.open_minibuffer(MinibufferMode::DescribeCommand, "Describe command: ", "");
    type_str(&mut ed, "hello world");
    let point = |ed: &Editor| ed.minibuffer.as_ref().unwrap().point;
    let value = |ed: &Editor| ed.minibuffer.as_ref().unwrap().value();

    ed.handle_key(KeyStroke::meta('b'));
    assert_eq!(point(&ed), 6);
    ed.handle_key(KeyStroke::meta('b'));
    assert_eq!(point(&ed), 0);
    ed.handle_key(KeyStroke::meta('f'));
    assert_eq!(point(&ed), 5);
    ed.handle_key(KeyStroke::meta('f'));
    assert_eq!(point(&ed), 11);

    ed.handle_key(KeyStroke::meta('<'));
    assert_eq!(point(&ed), 0);
    ed.handle_key(KeyStroke::meta('>'));
    assert_eq!(point(&ed), 11);

    ed.handle_key(KeyStroke::new(true, false, false, Key::Left));
    assert_eq!(point(&ed), 6);
    ed.handle_key(KeyStroke::new(true, false, false, Key::Right));
    assert_eq!(point(&ed), 11);

    // M-d kills the word after point and C-y yanks it back (same kill ring).
    ed.handle_key(KeyStroke::meta('<'));
    ed.handle_key(KeyStroke::meta('f'));
    ed.handle_key(KeyStroke::meta('d'));
    assert_eq!(value(&ed), "hello");
    ed.handle_key(KeyStroke::ctrl('y'));
    assert_eq!(value(&ed), "hello world");

    // M-DEL kills the previous word; C-k kills to end; C-y yanks from the
    // same kill ring.
    ed.handle_key(KeyStroke::new(false, true, false, Key::Backspace));
    assert_eq!(value(&ed), "hello ");
    ed.handle_key(KeyStroke::ctrl('y'));
    assert_eq!(value(&ed), "hello world");
    ed.handle_key(KeyStroke::ctrl('a'));
    ed.handle_key(KeyStroke::ctrl('k'));
    assert_eq!(value(&ed), "");
    ed.handle_key(KeyStroke::ctrl('y'));
    assert_eq!(value(&ed), "hello world");

    // C-Backspace behaves like M-DEL.
    ed.handle_key(KeyStroke::new(true, false, false, Key::Backspace));
    assert_eq!(value(&ed), "hello ");
}

#[cfg(unix)]
#[test]
fn fido_completion_follows_symlink_to_directory() {
    let dir = temp_dir("symlink_completion");
    fs::create_dir_all(dir.join("real")).unwrap();
    fs::write(dir.join("real/child.txt"), "x").unwrap();
    std::os::unix::fs::symlink("real", dir.join("link")).unwrap();

    let cands = cemacs::minibuffer::complete_path_fido("", &dir, false, true);
    let link = cands.iter().find(|c| c.display.starts_with("link")).unwrap();
    assert_eq!(link.display, "link/");
    let sub = cemacs::minibuffer::complete_path_fido("link/", &dir, false, true);
    assert!(sub.iter().any(|c| c.display == "child.txt"));

    let _ = fs::remove_dir_all(&dir);
}
