mod common;

use common::type_str;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::clipboard::Clipboard;
use cemacs::editor::{Editor, PrefixArg};
use cemacs::keymap::{CommandId, Key, KeyStroke};
use cemacs::minibuffer::MinibufferMode;
use cemacs::modes::ModeId;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_parity_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn press_tab(ed: &mut Editor) {
    ed.handle_key(KeyStroke::new(false, false, false, Key::Tab));
}

fn press_enter(ed: &mut Editor) {
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
}

#[test]
fn yank_pop_cycles_after_yank_and_opens_fido_history_otherwise() {
    let mut ed = Editor::new(80, 24);
    ed.push_kill("first", false, false);
    ed.push_kill("second", false, false);
    ed.active_buffer_mut().set_content("");
    ed.active_buffer_mut().point = 0;

    ed.handle_key(KeyStroke::ctrl('y'));
    assert_eq!(ed.active_buffer().text.to_string(), "second");

    // M-y right after C-y cycles to the previous entry in place.
    ed.handle_key(KeyStroke::meta('y'));
    assert_eq!(ed.active_buffer().text.to_string(), "first");

    // M-y when previous command was not a yank opens the fido yank history.
    ed.active_buffer_mut().set_content("");
    ed.active_buffer_mut().point = 0;
    ed.last_command = None;
    ed.handle_key(KeyStroke::meta('y'));
    let mini = ed.minibuffer.as_ref().expect("yank history prompt");
    assert_eq!(mini.mode, MinibufferMode::YankHistory);
    assert_eq!(mini.candidates.len(), 2);

    // Filter to "second" and insert it with RET.
    type_str(&mut ed, "second");
    press_enter(&mut ed);
    assert!(ed.minibuffer.is_none());
    assert_eq!(ed.active_buffer().text.to_string(), "second");
}

#[test]
fn mark_sexp_supports_negative_count_and_backward_extension() {
    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("(foo (bar)) baz");
        buf.point = 0;
    }
    // Mark one sexp with default count, then extend backward with negative count.
    ed.execute_command(CommandId::MarkSexp, None);
    assert_eq!(ed.active_buffer().mark, Some(0));
    assert_eq!(ed.active_buffer().point, 11);
    assert!(ed.active_buffer().mark_active);

    ed.execute_command(CommandId::MarkSexp, Some(PrefixArg::Numeric(-1)));
    assert!(ed.active_buffer().point <= 11);
    assert!(ed.active_buffer().mark_active);

    // Calling with negative count without an active mark sets mark before point.
    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("(foo (bar)) baz");
        buf.point = 11;
    }
    ed.execute_command(CommandId::MarkSexp, Some(PrefixArg::Numeric(-1)));
    assert_eq!(ed.active_buffer().point, 11);
    assert_eq!(ed.active_buffer().mark, Some(0));
    assert!(ed.active_buffer().mark_active);
}

#[test]
fn query_replace_restricts_replacements_to_active_region() {
    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("foo mid foo end foo");
        // Select the middle "foo" plus surrounding spaces so only one match is inside.
        buf.set_mark(3);
        buf.point = 11;
        buf.mark_active = true;
    }
    ed.execute_command(CommandId::QueryReplace, None);
    type_str(&mut ed, "foo\n");
    type_str(&mut ed, "bar\n");
    type_str(&mut ed, "!");
    // The second foo is replaced, first and last remain untouched.
    assert_eq!(ed.active_buffer().text.to_string(), "foo mid bar end foo");
}

#[test]
fn shell_and_compile_tab_completes_paths_without_dot_slash() {
    let dir = temp_dir("complete");
    fs::write(dir.join("alpha.txt"), "a").unwrap();
    fs::write(dir.join("beta.txt"), "b").unwrap();

    let mut ed = Editor::new(80, 24);
    ed.open_file(&dir.join("alpha.txt")).unwrap();
    ed.open_minibuffer(MinibufferMode::CompileCommand, "Compile command: ", "");
    type_str(&mut ed, "cat alp");
    press_tab(&mut ed);
    assert_eq!(
        ed.minibuffer.as_ref().unwrap().value(),
        "cat alpha.txt"
    );

    let mut ed2 = Editor::new(80, 24);
    ed2.open_file(&dir.join("alpha.txt")).unwrap();
    ed2.open_minibuffer(MinibufferMode::ShellCommand, "Shell command: ", "");
    type_str(&mut ed2, "cat alp");
    press_tab(&mut ed2);
    assert_eq!(
        ed2.minibuffer.as_ref().unwrap().value(),
        "cat alpha.txt"
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn minibuffer_yank_syncs_system_clipboard_and_undo_works() {
    let mut ed = Editor::new(80, 24);
    ed.clipboard = Clipboard::memory(Some("clip-text"));
    ed.open_minibuffer(MinibufferMode::ShellCommand, "Shell command: ", "");

    ed.handle_key(KeyStroke::ctrl('y'));
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "clip-text");

    // Undo the yanked paste.
    ed.handle_key(KeyStroke::ctrl('_'));
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "");

    // Redo restores it.
    ed.handle_key(KeyStroke::ctrl('?'));
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "clip-text");
}

#[test]
fn prog_mode_tab_indents_syntactically() {
    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.major_mode = ModeId::Rust;
        buf.set_content("fn main() {\n");
        buf.point = buf.text.len_chars();
    }
    press_tab(&mut ed);
    assert_eq!(ed.active_buffer().text.to_string(), "fn main() {\n    ");

    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.major_mode = ModeId::Python;
        buf.set_content("if x:\n");
        buf.point = buf.text.len_chars();
    }
    press_tab(&mut ed);
    assert_eq!(ed.active_buffer().text.to_string(), "if x:\n    ");
}
