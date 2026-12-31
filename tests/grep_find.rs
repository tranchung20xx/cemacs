use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use cemacs::compile::grep_find_command;
use cemacs::editor::Editor;
use cemacs::keymap::{CommandId, Key, KeyStroke};
use cemacs::minibuffer::MinibufferMode;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_grep_{label}_{}_{}",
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

fn rg_available() -> bool {
    Command::new("rg")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn wait_for_compilation(ed: &mut Editor) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while ed.compilation_running() && Instant::now() < deadline {
        ed.poll_compilation();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!ed.compilation_running(), "grep-find did not finish");
}

fn line_of(text: &str, needle: &str) -> usize {
    text.lines().position(|l| l.contains(needle)).expect(needle)
}

#[test]
fn grep_find_command_matches_requested_rg_flags_and_quotes_pattern() {
    assert_eq!(
        grep_find_command("the mark in here"),
        "rg -uu --no-heading --color=never -nSe 'the mark in here'"
    );
    assert_eq!(
        grep_find_command("it's $HOME"),
        "rg -uu --no-heading --color=never -nSe 'it'\\''s $HOME'"
    );
    // Edge cases drafted with the local llama.cpp model and verified/fixed.
    assert_eq!(
        grep_find_command("foo'bar"),
        "rg -uu --no-heading --color=never -nSe 'foo'\\''bar'"
    );
    assert_eq!(
        grep_find_command("foo$bar"),
        "rg -uu --no-heading --color=never -nSe 'foo$bar'"
    );
    assert_eq!(
        grep_find_command("foo\\bar"),
        "rg -uu --no-heading --color=never -nSe 'foo\\bar'"
    );
    assert_eq!(
        grep_find_command(""),
        "rg -uu --no-heading --color=never -nSe ''"
    );
}

#[test]
fn meta_g_r_binds_grep_find() {
    let mut ed = Editor::new(100, 30);
    ed.handle_key(KeyStroke::meta('g'));
    ed.handle_key(KeyStroke::char('r'));
    let mini = ed.minibuffer.as_ref().expect("M-g r opens grep-find");
    assert_eq!(mini.mode, MinibufferMode::GrepFind);
    assert_eq!(mini.prompt, "Grep find: ");
}

#[test]
fn grep_find_prompts_with_editable_command_template() {
    let template = "rg -uu --no-heading --color=never -nSe ''";
    let mut ed = Editor::new(100, 30);
    ed.execute_command(CommandId::GrepFind, None);
    let mini = ed.minibuffer.as_ref().expect("grep-find prompt");
    assert_eq!(mini.mode, MinibufferMode::GrepFind);
    assert_eq!(mini.prompt, "Grep find: ");
    assert_eq!(mini.value(), template);
    // Point starts between the quotes so typing fills in the pattern.
    assert_eq!(mini.point, template.len() - 1);

    type_str(&mut ed, "the mark");
    assert_eq!(
        ed.minibuffer.as_ref().unwrap().value(),
        "rg -uu --no-heading --color=never -nSe 'the mark'"
    );
    ed.handle_key(KeyStroke::ctrl('g'));
    assert!(ed.minibuffer.is_none());
    assert!(ed.compilation.is_none());
}

#[test]
fn grep_find_runs_in_focused_buffer_directory_and_jumps_to_result() {
    if !rg_available() {
        return;
    }
    let dir = temp_dir("focused");
    let sub = dir.join("sub");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("inside.txt"), "first\nneedle line\nlast\n").unwrap();
    fs::write(dir.join("outside.txt"), "needle outside\n").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_file(&sub.join("inside.txt")).unwrap();

    ed.execute_command(CommandId::GrepFind, None);
    assert_eq!(
        ed.minibuffer.as_ref().unwrap().mode,
        MinibufferMode::GrepFind
    );
    type_str(&mut ed, "needle\n");
    wait_for_compilation(&mut ed);

    assert_eq!(ed.active_buffer().name, "*compilation*");
    let text = ed.active_buffer().text.to_string();
    assert!(text.contains(
        "Grep started: rg -uu --no-heading --color=never -nSe 'needle'"
    ));
    assert!(text.contains("inside.txt:2:needle line"), "text: {text}");
    assert!(text.contains("Grep finished"), "text: {text}");
    assert!(!text.contains("outside.txt"), "searched wrong directory: {text}");

    let errors = &ed.compilation.as_ref().unwrap().errors;
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].line, 2);
    assert_eq!(errors[0].file, sub.join("inside.txt"));

    // RET on the result line jumps to the source line.
    let result_line = line_of(&text, "inside.txt:2:needle line");
    let start = ed.active_buffer().text.line_start(result_line);
    ed.active_buffer_mut().point = start;
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert_eq!(ed.active_buffer().name, "inside.txt");
    assert_eq!(ed.active_buffer().point, "first\n".len());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn grep_find_uu_includes_hidden_and_ignored_and_reports_no_matches_cleanly() {
    if !rg_available() {
        return;
    }
    let dir = temp_dir("uu");
    fs::write(dir.join("root.txt"), "root file\n").unwrap();
    fs::write(dir.join(".hidden.txt"), "hiddenneedle here\n").unwrap();
    fs::write(dir.join("ignored.txt"), "hiddenneedle ignored\n").unwrap();
    fs::write(dir.join(".ignore"), "ignored.txt\n").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_file(&dir.join("root.txt")).unwrap();

    // -uu searches hidden and .ignore'd files.
    ed.execute_command(CommandId::GrepFind, None);
    type_str(&mut ed, "hiddenneedle\n");
    wait_for_compilation(&mut ed);
    let text = ed.active_buffer().text.to_string();
    assert!(text.contains(".hidden.txt:1:hiddenneedle here"), "text: {text}");
    assert!(text.contains("ignored.txt:1:hiddenneedle ignored"), "text: {text}");
    assert!(text.contains("Grep finished"), "text: {text}");

    // No matches (rg exit code 1) is reported cleanly, not as abnormal exit.
    ed.execute_command(CommandId::GrepFind, None);
    type_str(&mut ed, "no_such_pattern_zzz\n");
    wait_for_compilation(&mut ed);
    let text = ed.active_buffer().text.to_string();
    assert!(text.contains("Grep finished with no matches"), "text: {text}");
    assert!(!text.contains("abnormally"), "text: {text}");
    assert!(ed.compilation.as_ref().unwrap().errors.is_empty());

    // M-p recalls the last full grep command from history.
    ed.execute_command(CommandId::GrepFind, None);
    ed.handle_key(KeyStroke::meta('p'));
    assert_eq!(
        ed.minibuffer.as_ref().unwrap().value(),
        "rg -uu --no-heading --color=never -nSe 'no_such_pattern_zzz'"
    );
    ed.handle_key(KeyStroke::ctrl('g'));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn grep_find_command_line_flags_can_be_edited() {
    if !rg_available() {
        return;
    }
    let dir = temp_dir("flags");
    fs::write(dir.join("a.txt"), "First\nsecond\n").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_file(&dir.join("a.txt")).unwrap();
    ed.execute_command(CommandId::GrepFind, None);

    // Replace the template with a command using an extra -i flag.
    ed.handle_key(KeyStroke::ctrl('a'));
    ed.handle_key(KeyStroke::ctrl('k'));
    let cmd = "rg -uu --no-heading --color=never -nSi 'FIRST'";
    type_str(&mut ed, cmd);
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    wait_for_compilation(&mut ed);

    assert_eq!(ed.compilation.as_ref().unwrap().command, cmd);
    let text = ed.active_buffer().text.to_string();
    assert!(text.contains(&format!("Grep started: {cmd}")), "text: {text}");
    assert!(text.contains("a.txt:1:First"), "text: {text}");

    let _ = fs::remove_dir_all(&dir);
}
