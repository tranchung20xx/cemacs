use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};
use cemacs::minibuffer::MinibufferMode;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir =
        std::env::temp_dir().join(format!("cemacs_bufdir_{label}_{}_{}", std::process::id(), n));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn type_str(ed: &mut Editor, s: &str) {
    for c in s.chars() {
        ed.handle_key(KeyStroke::char(c));
    }
}

#[test]
fn find_file_resolves_relative_to_focused_buffer_dir() {
    let dir = temp_dir("find_file");
    let one = dir.join("one.txt");
    let two = dir.join("two.txt");
    fs::write(&one, "1").unwrap();
    fs::write(&two, "2").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_file(&one).unwrap();
    assert_eq!(ed.active_buffer_dir(), dir);

    ed.open_minibuffer(MinibufferMode::FindFile, "Find file: ", "");
    type_str(&mut ed, "tw");
    let mini = ed.minibuffer.as_ref().unwrap();
    assert_eq!(mini.selected().unwrap().display, "two.txt");

    ed.handle_key(KeyStroke::new(false, false, false, Key::Tab));
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), "two.txt");
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert_eq!(
        fs::canonicalize(ed.active_buffer().path.as_ref().unwrap()).unwrap(),
        fs::canonicalize(&two).unwrap()
    );
    assert_eq!(ed.active_buffer().text.to_string(), "2");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn find_file_and_dired_initial_dir_follows_buffer() {
    let dir = temp_dir("initial");
    let file = dir.join("a.txt");
    fs::write(&file, "a").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_file(&file).unwrap();

    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('f'));
    let expected = format!("{}/", dir.display());
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), expected);
    ed.handle_key(KeyStroke::ctrl('g'));

    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char('d'));
    assert_eq!(ed.minibuffer.as_ref().unwrap().value(), expected);
    ed.handle_key(KeyStroke::ctrl('g'));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dired_buffer_dir_is_its_own_directory() {
    let dir = temp_dir("dired");
    let sub = dir.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let file = sub.join("a.txt");
    fs::write(&file, "a").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_file(&file).unwrap();
    assert_eq!(ed.active_buffer_dir(), sub);

    ed.open_directory(&dir).unwrap();
    assert_eq!(
        ed.active_buffer_dir(),
        fs::canonicalize(&dir).unwrap()
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn compile_command_uses_focused_buffer_dir() {
    let dir = temp_dir("compile");
    let file = dir.join("a.txt");
    fs::write(&file, "a").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_file(&file).unwrap();
    ed.open_minibuffer(MinibufferMode::CompileCommand, "Compile command: ", "");
    ed.minibuffer.as_mut().unwrap().set_value("true");
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));

    assert_eq!(ed.compilation.as_ref().unwrap().dir, dir);

    let _ = fs::remove_dir_all(&dir);
}