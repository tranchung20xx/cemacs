mod common;

use common::type_str;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use cemacs::buffer::Buffer;
use cemacs::commands;
use cemacs::display::Renderer;
use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};
use cemacs::minibuffer::{self, MinibufferMode};
use cemacs::modes::ModeId;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_easy_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn enter() -> KeyStroke {
    KeyStroke::new(false, false, false, Key::Enter)
}

#[test]
fn kill_buffer_prefers_current_buffer_candidate() {
    let mut ed = Editor::new(80, 24);
    let a = ed.alloc_buffer_id();
    ed.buffers.push(Buffer::new(a, "aaa"));
    let z = ed.alloc_buffer_id();
    ed.buffers.push(Buffer::new(z, "zzz"));
    ed.switch_active_window_to_buffer(z);

    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char('k'));
    let mini = ed.minibuffer.as_ref().expect("kill-buffer prompt");
    assert_eq!(mini.mode, MinibufferMode::KillBuffer);
    assert_eq!(mini.candidates[0].display, "zzz");

    ed.handle_key(KeyStroke::new(false, false, false, Key::Tab));
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "zzz");
    ed.handle_key(enter());
    assert!(ed.buffers.iter().all(|b| b.name != "zzz"));
}

#[test]
fn hidden_fido_modes_have_no_candidates() {
    for mode in [
        MinibufferMode::ShellCommand,
        MinibufferMode::AsyncShellCommand,
        MinibufferMode::QueryReplaceSearch,
        MinibufferMode::QueryReplaceWith,
        MinibufferMode::YesNoQuit,
        MinibufferMode::YesNoKillBuffer,
        MinibufferMode::DiredDeleteConfirm,
        MinibufferMode::FindTag,
        MinibufferMode::CompileCommand,
        MinibufferMode::GrepFind,
    ] {
        assert!(!mode.shows_inline_completions(), "{mode:?}");
        let mut ed = Editor::new(80, 24);
        ed.history.push(mode, "old-value".to_string());
        ed.open_minibuffer(mode, "Prompt: ", "");
        assert!(
            ed.minibuffer.as_ref().unwrap().candidates.is_empty(),
            "{mode:?} should not show fido candidates"
        );
    }
}

#[test]
fn ffap_prompt_uses_find_file_path_completion() {
    let dir = temp_dir("ffap");
    let alpha = dir.join("alpha.txt");
    let beta = dir.join("beta.txt");
    fs::write(&alpha, "alpha\n").unwrap();
    fs::write(&beta, "beta\n").unwrap();

    let mut ed = Editor::new(80, 24);
    ed.open_file(&alpha).unwrap();
    ed.history
        .push(MinibufferMode::FindFileAtPoint, "history-entry".to_string());
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("see beta.txt");
        buf.point = "see be".len();
    }

    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('d'));
    let mini = ed.minibuffer.as_ref().expect("ffap prompt");
    assert_eq!(mini.mode, MinibufferMode::FindFileAtPoint);
    assert!(mini.mode.shows_inline_completions());
    assert!(mini.candidates.iter().any(|c| c.display == "beta.txt"));
    assert!(mini.candidates.iter().all(|c| c.display != "history-entry"));

    ed.handle_key(KeyStroke::ctrl('a'));
    ed.handle_key(KeyStroke::ctrl('k'));
    type_str(&mut ed, "beta");
    ed.handle_key(KeyStroke::new(false, false, false, Key::Tab));
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "beta.txt");
    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().path.as_deref(), Some(beta.as_path()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn tilde_path_completion_keeps_tilde_prefix() {
    let Some(home) = std::env::var_os("HOME") else {
        return;
    };
    let home = PathBuf::from(home);
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let name = format!(".cemacs_tilde_{}_{}", std::process::id(), n);
    let dir = home.join(&name);
    let _ = fs::remove_dir_all(&dir);
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    fs::write(dir.join("inside.txt"), "x").unwrap();

    let input = format!("~/{name}/");
    let cands = minibuffer::complete_path_fido(&input, Path::new("/"), false, true);
    let inside = cands
        .iter()
        .find(|c| c.display == "inside.txt")
        .expect("inside candidate");
    assert_eq!(inside.value, format!("~/{name}/inside.txt"));
    assert!(!inside.value.starts_with(home.to_string_lossy().as_ref()));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn visit_tags_table_uses_find_file_style_path_completion() {
    let dir = temp_dir("tags_ui");
    let sub = dir.join("sub");
    fs::create_dir(&sub).unwrap();
    fs::write(dir.join("main.rs"), "fn main() {}\n").unwrap();
    fs::write(
        sub.join("TAGS"),
        "\x0c\nmain.rs,1\nmain\x7fmain\x011,0\n",
    )
    .unwrap();

    let mut ed = Editor::new(100, 24);
    ed.open_file(&dir.join("main.rs")).unwrap();
    ed.execute_command(cemacs::keymap::CommandId::VisitTagsTable, None);
    let mini = ed.minibuffer.as_ref().unwrap();
    assert_eq!(mini.mode, MinibufferMode::VisitTagsTable);
    assert!(mini.mode.is_path_mode());
    assert!(mini.mode.shows_inline_completions());

    ed.handle_key(KeyStroke::ctrl('a'));
    ed.handle_key(KeyStroke::ctrl('k'));
    let mini = ed.minibuffer.as_ref().unwrap();
    assert!(mini.candidates.iter().any(|c| c.display == "sub/"));
    type_str(&mut ed, "sub");
    // RET on a directory candidate drills into it instead of submitting.
    ed.handle_key(enter());
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "sub/");
    assert!(ed
        .minibuffer
        .as_ref()
        .unwrap()
        .candidates
        .iter()
        .any(|c| c.display == "TAGS"));
    type_str(&mut ed, "TAGS");
    ed.handle_key(enter());
    assert!(ed.minibuffer.is_none());
    assert_eq!(ed.tags.as_ref().map(cemacs::tags::TagTable::len), Some(1));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn switch_to_new_buffer_detects_mode_from_name() {
    let mut ed = Editor::new(80, 24);
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char('b'));
    type_str(&mut ed, "tool.py\n");
    assert_eq!(ed.active_buffer().major_mode, ModeId::Python);
}

#[test]
fn compilation_jump_to_missing_file_shows_message() {
    let dir = temp_dir("compile_missing");
    let mut ed = Editor::new(100, 30);
    commands::start_compilation(&mut ed, "printf 'ghost.rs:2:1: error: nope\\n'", &dir);
    let deadline = Instant::now() + Duration::from_secs(5);
    while ed.compilation_running() && Instant::now() < deadline {
        ed.poll_compilation();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!ed.compilation_running());

    ed.handle_key(KeyStroke::meta('g'));
    ed.handle_key(KeyStroke::char('n'));
    assert_eq!(ed.active_buffer().major_mode, ModeId::Compilation);
    assert!(
        ed.echo_msg
            .as_deref()
            .is_some_and(|m| m.contains("File not found")),
        "message: {:?}",
        ed.echo_msg
    );
    assert!(ed.buffers.iter().all(|b| b.name != "ghost.rs"));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn line_end_markers_are_not_rendered() {
    let long = "a".repeat(80);
    let mut ed = Editor::new(20, 6);
    ed.show_line_numbers = false;
    ed.active_buffer_mut().set_content(&long);
    ed.active_buffer_mut().point = 0;
    let mut renderer = Renderer::new(20, 6);

    ed.truncate_lines = true;
    let frame = renderer.render(&mut ed);
    assert_ne!(frame.cells[19].ch, '$');

    ed.truncate_lines = false;
    let frame = renderer.render(&mut ed);
    assert_ne!(frame.cells[19].ch, '\\');
}

#[test]
fn fido_unselected_candidates_use_normal_text_color() {
    let dir = temp_dir("fido_color");
    fs::write(dir.join("a.txt"), "a").unwrap();
    fs::write(dir.join("b.txt"), "b").unwrap();
    let mut ed = Editor::new(100, 10);
    let initial = format!("{}/", dir.display());
    ed.open_minibuffer(MinibufferMode::FindFile, "Find file: ", &initial);

    let mut renderer = Renderer::new(100, 10);
    let theme = ed.theme;
    let frame = renderer.render(&mut ed);
    let row: String = (0..100).map(|x| frame.cells[9 * 100 + x].ch).collect();
    let x = row.find("b.txt").expect("b.txt candidate rendered");
    assert_eq!(frame.cells[9 * 100 + x].fg, theme.fg);
    let _ = fs::remove_dir_all(&dir);
}
