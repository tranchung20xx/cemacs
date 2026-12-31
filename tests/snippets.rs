use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::editor::Editor;
use cemacs::keymap::{CommandId, Key, KeyStroke};
use cemacs::modes::ModeId;
use cemacs::snippet::{SnippetBook, parse_snippets};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_snip_{label}_{}_{}",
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

#[test]
fn tab_auto_expands_trigger_with_indentation_and_undoes_once() {
    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.major_mode = ModeId::Rust;
        buf.set_content("fn");
        buf.point = 2;
    }
    press_tab(&mut ed);
    assert_eq!(ed.active_buffer().text.to_string(), "fn main() {\n    \n}");
    assert_eq!(ed.active_buffer().point, "fn main() {\n    \n}".len());

    ed.handle_key(KeyStroke::ctrl('/'));
    assert_eq!(ed.active_buffer().text.to_string(), "fn");

    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.major_mode = ModeId::Rust;
        buf.set_content("    fn");
        buf.point = 6;
    }
    press_tab(&mut ed);
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "    fn main() {\n        \n    }"
    );
}

#[test]
fn non_trigger_tab_still_indents() {
    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.major_mode = ModeId::Rust;
        buf.set_content("    x");
        buf.point = 5;
    }
    press_tab(&mut ed);
    assert_eq!(ed.active_buffer().text.to_string(), "    x   ");
}

#[test]
fn user_snippets_override_builtins_and_apply_globally() {
    let dir = temp_dir("user");
    let path = dir.join("snippets");
    fs::write(
        &path,
        "# comment\nfn\t// user fn\ncustom\thello\\nworld\n",
    )
    .unwrap();

    let mut ed = Editor::new(80, 24);
    ed.snippets.load_user_from(&path).unwrap();
    assert_eq!(ed.snippets.user_snippets().len(), 2);

    {
        let buf = ed.active_buffer_mut();
        buf.major_mode = ModeId::Rust;
        buf.set_content("fn");
        buf.point = 2;
    }
    press_tab(&mut ed);
    assert_eq!(ed.active_buffer().text.to_string(), "// user fn");

    // User snippets are global (Fundamental mode here) and indented.
    {
        let buf = ed.active_buffer_mut();
        buf.major_mode = ModeId::Fundamental;
        buf.set_content("  custom");
        buf.point = 8;
    }
    press_tab(&mut ed);
    assert_eq!(ed.active_buffer().text.to_string(), "  hello\n  world");

    let parsed = parse_snippets("a\tb\\tc\nbad\n");
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].body, "b\tc");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn insert_snippet_command_picks_and_inserts_body() {
    let dir = temp_dir("insert");
    let path = dir.join("snippets");
    fs::write(&path, "greet\tHello, world!\n").unwrap();

    let mut ed = Editor::new(80, 24);
    ed.snippets.load_user_from(&path).unwrap();
    ed.active_buffer_mut().set_content("  ");
    ed.active_buffer_mut().point = 2;

    ed.execute_command(CommandId::InsertSnippet, None);
    assert!(ed.minibuffer.is_some());
    for c in "greet".chars() {
        ed.handle_key(KeyStroke::char(c));
    }
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));

    assert!(ed.minibuffer.is_none());
    assert_eq!(ed.active_buffer().text.to_string(), "  Hello, world!");
    assert_eq!(ed.active_buffer().point, "  Hello, world!".len());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn snippet_tab_respects_read_only_and_active_region() {
    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.major_mode = ModeId::Rust;
        buf.set_content("fn");
        buf.point = 2;
        buf.read_only = true;
    }
    press_tab(&mut ed);
    assert_eq!(ed.active_buffer().text.to_string(), "fn");

    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.major_mode = ModeId::Rust;
        buf.set_content("fn");
        buf.point = 2;
        buf.set_mark(0);
    }
    press_tab(&mut ed);
    assert_ne!(ed.active_buffer().text.to_string(), "fn main() {\n    \n}");
}

#[test]
fn snippet_book_builtin_lookup_is_mode_scoped() {
    let book = SnippetBook::builtin();
    assert!(book.find(ModeId::Rust, "fn").is_some());
    assert!(book.find(ModeId::Fundamental, "fn").is_none());
    assert!(book.find(ModeId::Python, "def").is_some());
}
