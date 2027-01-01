mod common;
use common::type_str;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use cemacs::editor::{Editor, PrefixArg};
use cemacs::keymap::{CommandId, KeyStroke};
use cemacs::modes::ModeId;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_shell_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn wait_async(ed: &mut Editor) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while ed.compilation_running() && Instant::now() < deadline {
        ed.poll_compilation();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!ed.compilation_running());
}

fn point_at_dired_name(ed: &mut Editor, name: &str) {
    let line = ed
        .active_buffer()
        .dired
        .as_ref()
        .unwrap()
        .entries
        .iter()
        .position(|e| e.name == name)
        .unwrap()
        + cemacs::dired::HEADER_LINES;
    let buf = ed.active_buffer_mut();
    let (s, e) = buf.text.line_range(line);
    let text = buf.text.slice(s, e);
    let col = cemacs::dired::entry_name_col(&text).unwrap_or(cemacs::dired::NAME_COL);
    buf.point = (s + col).min(e);
}

#[test]
fn shell_command_runs_in_focused_buffer_directory() {
    let dir = temp_dir("dir");
    let file = dir.join("note.txt");
    fs::write(&file, "x").unwrap();
    let mut ed = Editor::new(100, 20);
    ed.open_file(&file).unwrap();

    ed.handle_key(KeyStroke::meta('!'));
    type_str(&mut ed, "pwd\n");
    let expected = fs::canonicalize(&dir).unwrap();
    let got = ed.echo_msg.clone().unwrap_or_default();
    assert_eq!(fs::canonicalize(got.trim()).unwrap(), expected);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn shell_command_multiline_output_uses_output_buffer() {
    let dir = temp_dir("out");
    let file = dir.join("note.txt");
    fs::write(&file, "x").unwrap();
    let mut ed = Editor::new(100, 20);
    ed.open_file(&file).unwrap();

    ed.handle_key(KeyStroke::meta('!'));
    type_str(&mut ed, "printf 'alpha\\nbeta\\n'\n");
    assert_eq!(ed.active_buffer().name, "*Shell Command Output*");
    assert!(ed.active_buffer().read_only);
    let text = ed.active_buffer().text.to_string();
    assert!(text.contains("alpha"), "{text:?}");
    assert!(text.contains("beta"), "{text:?}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn shell_command_with_prefix_inserts_output_at_point() {
    let dir = temp_dir("insert");
    let file = dir.join("note.txt");
    fs::write(&file, "ab").unwrap();
    let mut ed = Editor::new(100, 20);
    ed.open_file(&file).unwrap();
    ed.active_buffer_mut().point = 1;

    ed.execute_command(CommandId::ShellCommand, Some(PrefixArg::Universal(1)));
    type_str(&mut ed, "printf 'ZZ'\n");
    assert_eq!(ed.active_buffer().name, "note.txt");
    assert_eq!(ed.active_buffer().text.to_string(), "aZZb");
    assert_eq!(ed.active_buffer().point, 3);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn async_shell_command_streams_and_finishes() {
    let dir = temp_dir("async");
    let file = dir.join("note.txt");
    fs::write(&file, "x").unwrap();
    let mut ed = Editor::new(100, 20);
    ed.open_file(&file).unwrap();

    ed.handle_key(KeyStroke::meta('&'));
    type_str(&mut ed, "printf 'async-out\\n'\n");
    assert_eq!(ed.active_buffer().name, "*Async Shell Command*");
    assert_eq!(ed.active_buffer().major_mode, ModeId::Compilation);
    wait_async(&mut ed);
    let text = ed.active_buffer().text.to_string();
    assert!(text.contains("async-out"), "{text:?}");
    assert!(text.contains("Shell command finished"), "{text:?}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dired_bang_substitutes_marked_and_current_files() {
    let dir = temp_dir("dired");
    fs::write(dir.join("a b.txt"), "a").unwrap();
    fs::write(dir.join("c.txt"), "c").unwrap();
    let mut ed = Editor::new(100, 20);
    ed.open_directory(&dir).unwrap();
    point_at_dired_name(&mut ed, "a b.txt");

    // `*` expands to shell-quoted target names.
    ed.handle_key(KeyStroke::char('!'));
    type_str(&mut ed, "printf '<%s>' *\n");
    assert_eq!(ed.echo_msg.as_deref(), Some("<a b.txt>"));

    // Mark both files and run a command without placeholders: it is
    // appended once per target.
    point_at_dired_name(&mut ed, "a b.txt");
    ed.handle_key(KeyStroke::char('m'));
    ed.handle_key(KeyStroke::char('m'));
    ed.handle_key(KeyStroke::char('!'));
    type_str(&mut ed, "printf '[%s]\\n'\n");
    assert_eq!(ed.active_buffer().name, "*Shell Command Output*");
    let text = ed.active_buffer().text.to_string();
    assert!(text.contains("[a b.txt]"), "{text:?}");
    assert!(text.contains("[c.txt]"), "{text:?}");
    let _ = fs::remove_dir_all(&dir);
}
