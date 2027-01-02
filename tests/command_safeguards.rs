mod common;

use common::type_str;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::editor::Editor;
use cemacs::keymap::{CommandId, KeyStroke};
use cemacs::minibuffer::MinibufferMode;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_safeguards_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn save_buffers_kill_terminal_warns_and_exits_without_saving() {
    let dir = temp_dir("exit");
    let file = dir.join("a.txt");
    fs::write(&file, "one").unwrap();

    let mut ed = Editor::new(80, 24);
    ed.open_file(&file).unwrap();
    type_str(&mut ed, "A");

    ed.execute_command(CommandId::SaveBuffersKillTerminal, None);
    assert!(!ed.quit);
    let mini = ed.minibuffer.as_ref().expect("exit warning");
    assert_eq!(mini.mode, MinibufferMode::YesNoQuit);
    assert_eq!(
        mini.prompt,
        "Modified buffers exist; exit anyway? (yes/no) "
    );

    type_str(&mut ed, "no\n");
    assert!(!ed.quit);
    assert!(ed.minibuffer.is_none());
    assert_eq!(fs::read_to_string(&file).unwrap(), "one");

    ed.execute_command(CommandId::SaveBuffersKillTerminal, None);
    type_str(&mut ed, "yes\n");
    assert!(ed.quit);
    assert_eq!(fs::read_to_string(&file).unwrap(), "one");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn save_buffers_kill_terminal_exits_immediately_when_clean() {
    let mut ed = Editor::new(80, 24);
    ed.execute_command(CommandId::SaveBuffersKillTerminal, None);
    assert!(ed.quit);
    assert!(ed.minibuffer.is_none());
}

#[test]
fn keyboard_quit_cancels_exit_prompt_and_aborts_command() {
    let dir = temp_dir("quit");
    let file = dir.join("a.txt");
    fs::write(&file, "one").unwrap();

    let mut ed = Editor::new(80, 24);
    ed.open_file(&file).unwrap();
    type_str(&mut ed, "X");
    ed.execute_command(CommandId::SaveBuffersKillTerminal, None);
    assert!(ed.minibuffer.is_some());

    ed.handle_key(KeyStroke::ctrl('g'));
    assert!(ed.minibuffer.is_none());
    assert!(!ed.quit);
    assert!(ed.active_buffer().modified);
    assert_eq!(fs::read_to_string(&file).unwrap(), "one");

    // Invoking the command directly also clears transient state like a prefix.
    ed.execute_command(CommandId::UniversalArgument, None);
    assert!(ed.prefix_arg.is_some());
    ed.execute_command(CommandId::KeyboardQuit, None);
    assert!(ed.prefix_arg.is_none());
    assert_eq!(ed.echo_msg.as_deref(), Some("Quit"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn revert_buffer_reloads_immediately_without_prompt() {
    let dir = temp_dir("revert");
    let file = dir.join("a.txt");
    fs::write(&file, "one").unwrap();

    let mut ed = Editor::new(80, 24);
    ed.open_file(&file).unwrap();
    type_str(&mut ed, "X");
    fs::write(&file, "changed on disk").unwrap();

    ed.execute_command(CommandId::RevertBuffer, None);
    assert!(ed.minibuffer.is_none());
    assert_eq!(ed.active_buffer().text.to_string(), "changed on disk");
    assert!(!ed.active_buffer().modified);
    assert_eq!(ed.echo_msg.as_deref(), Some("Reverted from disk"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn join_line_refuses_read_only_buffers() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("foo\nbar");
    ed.active_buffer_mut().read_only = true;

    ed.execute_command(CommandId::JoinLine, None);
    assert_eq!(ed.active_buffer().text.to_string(), "foo\nbar");
    assert_eq!(ed.echo_msg.as_deref(), Some("Buffer is read-only"));
}
