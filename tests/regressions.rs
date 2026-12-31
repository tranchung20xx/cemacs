use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::buffer::Buffer;
use cemacs::display::Renderer;
use cemacs::editor::Editor;
use cemacs::keymap::{CommandId, Key, KeyStroke};
use cemacs::minibuffer::MinibufferMode;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_reg_{label}_{}_{}",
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

fn enter(ed: &mut Editor) {
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
}

#[test]
fn prefix_argument_counts_are_capped_and_do_not_overflow() {
    use cemacs::editor::{PrefixArg, MAX_PREFIX_COUNT};

    assert_eq!(PrefixArg::Universal(u32::MAX).count(), MAX_PREFIX_COUNT);
    assert_eq!(PrefixArg::Numeric(i64::MAX).count(), MAX_PREFIX_COUNT);
    assert_eq!(PrefixArg::Numeric(i64::MIN).count(), -MAX_PREFIX_COUNT);

    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("abcdef");
    ed.active_buffer_mut().point = 0;
    for _ in 0..40 {
        ed.handle_key(KeyStroke::ctrl('u'));
    }
    ed.handle_key(KeyStroke::ctrl('f'));
    assert_eq!(ed.active_buffer().point, 6);

    // A very long numeric prefix saturates instead of overflowing.
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("abc");
    ed.active_buffer_mut().point = 2;
    ed.handle_key(KeyStroke::meta('9'));
    for _ in 0..100 {
        ed.handle_key(KeyStroke::char('9'));
    }
    ed.handle_key(KeyStroke::ctrl('b'));
    assert_eq!(ed.active_buffer().point, 0);
}

#[test]
fn prefix_argument_repetition_sign_and_zero() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("abcdefghijklmnopqrstuvwxyz0123456789");
    ed.active_buffer_mut().point = 0;

    // C-u C-u C-f moves 16 characters.
    ed.handle_key(KeyStroke::ctrl('u'));
    ed.handle_key(KeyStroke::ctrl('u'));
    ed.handle_key(KeyStroke::ctrl('f'));
    assert_eq!(ed.active_buffer().point, 16);

    // C-u - 3 C-f moves backward 3 characters.
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("abcdefghijklmnopqrstuvwxyz");
    ed.active_buffer_mut().point = 10;
    ed.handle_key(KeyStroke::ctrl('u'));
    ed.handle_key(KeyStroke::char('-'));
    ed.handle_key(KeyStroke::char('3'));
    ed.handle_key(KeyStroke::ctrl('f'));
    assert_eq!(ed.active_buffer().point, 7);

    // M-0 C-f is a no-op.
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("abcdef");
    ed.active_buffer_mut().point = 2;
    ed.handle_key(KeyStroke::meta('0'));
    ed.handle_key(KeyStroke::ctrl('f'));
    assert_eq!(ed.active_buffer().point, 2);
}

#[test]
fn forward_isearch_extends_current_match() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("xfoo foo");
    ed.active_buffer_mut().point = 0;

    ed.handle_key(KeyStroke::ctrl('s'));
    type_str(&mut ed, "fo");
    assert_eq!(ed.active_buffer().point, 3);
    type_str(&mut ed, "o");
    assert_eq!(ed.active_buffer().point, 4);
    let is = ed.isearch.as_ref().unwrap();
    assert_eq!(is.current_match(), Some((1, 4)));
    assert!(!is.wrapped);

    // Repeating C-s advances to the second match without wrapping.
    ed.handle_key(KeyStroke::ctrl('s'));
    assert_eq!(ed.active_buffer().point, 8);
    let is = ed.isearch.as_ref().unwrap();
    assert_eq!(is.current_match(), Some((5, 8)));
    assert!(!is.wrapped);

    ed.handle_key(KeyStroke::ctrl('g'));
}

#[test]
fn query_replace_regex_multibyte_and_modifier_keys() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("éé éé");
    ed.active_buffer_mut().point = 0;

    ed.handle_key(KeyStroke::ctrl_meta('%'));
    type_str(&mut ed, "(é+)\n");
    type_str(&mut ed, "<$1>\n");
    assert!(ed.query_replace.is_some());
    assert_eq!(ed.query_replace.as_ref().unwrap().current, Some((0, 4)));

    // Replace the first match; advancing must use the expanded length.
    ed.handle_key(KeyStroke::char('y'));
    assert_eq!(ed.active_buffer().text.to_string(), "<éé> éé");
    assert_eq!(ed.query_replace.as_ref().unwrap().current, Some((7, 11)));

    // C-y and M-n must not be treated as y/n in query-replace mode.
    ed.handle_key(KeyStroke::ctrl('y'));
    ed.handle_key(KeyStroke::meta('n'));
    assert_eq!(ed.active_buffer().text.to_string(), "<éé> éé");
    assert!(ed.query_replace.is_some());

    // Skip the second match and finish.
    ed.handle_key(KeyStroke::char('n'));
    assert!(ed.query_replace.is_none());
    assert_eq!(ed.active_buffer().text.to_string(), "<éé> éé");
    assert_eq!(ed.echo_msg.as_deref(), Some("Replaced 1 occurrence(s)"));
}

#[test]
fn query_replace_empty_regex_match_does_not_panic() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("éaé");
    ed.active_buffer_mut().point = 0;

    ed.handle_key(KeyStroke::ctrl_meta('%'));
    type_str(&mut ed, "x*\n");
    enter(&mut ed); // empty replacement
    assert!(ed.query_replace.is_some());
    for _ in 0..4 {
        ed.handle_key(KeyStroke::char('n'));
    }
    ed.handle_key(KeyStroke::char('q'));
    assert!(ed.query_replace.is_none());
}

#[test]
fn save_some_buffers_does_not_touch_unmodified_or_non_file_buffers() {
    let dir = temp_dir("save_some");
    let file = dir.join("a.txt");
    fs::write(&file, "a  \n").unwrap();

    let mut ed = Editor::new(80, 24);
    ed.open_file(&file).unwrap();

    let scratch_id = ed.alloc_buffer_id();
    let mut scratch = Buffer::new(scratch_id, "*other*");
    scratch.set_content("s  \n");
    scratch.modified = true;
    ed.buffers.push(scratch);

    ed.execute_command(CommandId::SaveSomeBuffers, None);
    assert_eq!(fs::read_to_string(&file).unwrap(), "a  \n");
    let file_buf = ed.buffers.iter().find(|b| b.name == "a.txt").unwrap();
    assert_eq!(file_buf.text.to_string(), "a  \n");
    assert!(!file_buf.modified);
    let other = ed.buffers.iter().find(|b| b.name == "*other*").unwrap();
    assert_eq!(other.text.to_string(), "s  \n");
    assert!(other.modified);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn write_file_with_same_basename_keeps_buffer_name() {
    let dir = temp_dir("write_file");
    let d1 = dir.join("one");
    let d2 = dir.join("two");
    fs::create_dir_all(&d1).unwrap();
    fs::create_dir_all(&d2).unwrap();
    let f1 = d1.join("notes.txt");
    fs::write(&f1, "hello\n").unwrap();

    let mut ed = Editor::new(80, 24);
    ed.open_file(&f1).unwrap();
    assert_eq!(ed.active_buffer().name, "notes.txt");

    let target = d2.join("notes.txt");
    ed.execute_command(CommandId::WriteFile, None);
    if let Some(m) = ed.minibuffer.as_mut() {
        m.set_value(&target.to_string_lossy());
        m.candidates.clear();
    }
    enter(&mut ed);

    assert_eq!(ed.active_buffer().name, "notes.txt");
    assert_eq!(fs::read_to_string(&target).unwrap(), "hello");

    // Writing to the same path again also keeps the name.
    ed.execute_command(CommandId::WriteFile, None);
    if let Some(m) = ed.minibuffer.as_mut() {
        m.set_value(&f1.to_string_lossy());
        m.candidates.clear();
    }
    enter(&mut ed);
    assert_eq!(ed.active_buffer().name, "notes.txt");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn killing_modified_scratch_buffer_prompts() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("keep me");
    ed.active_buffer_mut().insert_at_point("!", false);
    assert!(ed.active_buffer().modified);

    ed.execute_command(CommandId::KillBuffer, None);
    enter(&mut ed); // default: current buffer
    assert_eq!(
        ed.minibuffer.as_ref().map(|m| m.mode),
        Some(MinibufferMode::YesNoKillBuffer)
    );
    assert!(ed.buffers.iter().any(|b| b.name == "*scratch*"));
}

#[test]
fn quoted_insert_handles_escape_and_active_selection() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("");
    ed.active_buffer_mut().point = 0;

    ed.handle_key(KeyStroke::ctrl('q'));
    ed.handle_key(KeyStroke::new(false, false, false, Key::Esc));
    assert_eq!(ed.active_buffer().text.to_string(), "\x1b");

    // Quoted insert replaces an active region.
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("hello");
    ed.active_buffer_mut().point = 0;
    ed.execute_command(CommandId::MarkWholeBuffer, None);
    ed.handle_key(KeyStroke::ctrl('q'));
    ed.handle_key(KeyStroke::char('x'));
    assert_eq!(ed.active_buffer().text.to_string(), "x");
}

#[test]
fn switch_buffer_resets_horizontal_scroll() {
    let mut ed = Editor::new(30, 8);
    ed.show_line_numbers = false;
    ed.truncate_lines = true;
    ed.active_buffer_mut().set_content(&"y".repeat(100));
    ed.active_buffer_mut().point = 0;
    ed.handle_key(KeyStroke::ctrl('e'));
    assert!(ed.windows.find(ed.active_window).unwrap().hscroll > 0);

    let id = ed.alloc_buffer_id();
    let mut other = Buffer::new(id, "other");
    other.set_content("short");
    ed.buffers.push(other);
    ed.switch_active_window_to_buffer(id);
    assert_eq!(ed.windows.find(ed.active_window).unwrap().hscroll, 0);
}

#[test]
fn dired_view_does_not_leave_file_read_only() {
    let dir = temp_dir("dired_view");
    let file = dir.join("f.txt");
    fs::write(&file, "abc").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_directory(&dir).unwrap();
    let line = {
        let dired = ed.active_buffer().dired.as_ref().unwrap();
        dired.entries.iter().position(|e| e.name == "f.txt").unwrap()
            + cemacs::dired::HEADER_LINES
    };
    ed.active_buffer_mut().point = ed.active_buffer_mut().text.line_start(line);
    ed.handle_key(KeyStroke::char('v'));
    assert_eq!(ed.active_buffer().path.as_deref(), Some(file.as_path()));
    assert!(!ed.active_buffer().read_only);
    ed.handle_key(KeyStroke::char('X'));
    assert_eq!(ed.active_buffer().text.to_string(), "Xabc");

    // Reopening the same file later is still editable.
    ed.open_file(&file).unwrap();
    assert!(!ed.active_buffer().read_only);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn wrapped_lines_move_by_visual_rows() {
    let mut ed = Editor::new(30, 8);
    ed.show_line_numbers = false;
    ed.active_buffer_mut().set_content(&"x".repeat(200));
    ed.active_buffer_mut().point = 0;

    // Content width 30: one visual row per 30 bytes.
    ed.handle_key(KeyStroke::ctrl('n'));
    assert_eq!(ed.active_buffer().point, 30);
    ed.handle_key(KeyStroke::ctrl('n'));
    assert_eq!(ed.active_buffer().point, 60);
    ed.handle_key(KeyStroke::ctrl('p'));
    assert_eq!(ed.active_buffer().point, 30);
    ed.handle_key(KeyStroke::ctrl('p'));
    assert_eq!(ed.active_buffer().point, 0);

    // Page down moves 4 visual rows (window text height 6 - 2).
    ed.handle_key(KeyStroke::ctrl('v'));
    assert_eq!(ed.active_buffer().point, 120);
}

#[test]
fn long_minibuffer_input_scrolls_horizontally() {
    let mut ed = Editor::new(30, 6);
    ed.open_minibuffer(MinibufferMode::FindFile, "Find file: ", "");
    let long: String = (0..80).map(|i| (b'a' + (i % 26) as u8) as char).collect();
    type_str(&mut ed, &long);

    let mut renderer = Renderer::new(30, 6);
    let frame = renderer.render(&mut ed);
    assert_eq!(frame.cursor.1, 5);
    assert!(frame.cursor.0 < 30);
    let last = long.chars().last().unwrap();
    let row_start = 5 * 30;
    assert!(
        frame.cells[row_start..row_start + 30]
            .iter()
            .any(|c| c.ch == last),
        "last input char should be visible"
    );
    assert_eq!(frame.cursor.0, 29);
}

#[test]
fn query_replace_bang_runs_one_pass_and_undoes_once() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("cat dog cat");
    ed.active_buffer_mut().point = 0;

    ed.handle_key(KeyStroke::ctrl_meta('%'));
    type_str(&mut ed, "(cat)\n");
    type_str(&mut ed, "X$1\n");
    assert!(ed.query_replace.is_some());

    ed.handle_key(KeyStroke::char('!'));
    assert!(ed.query_replace.is_none());
    assert_eq!(ed.active_buffer().text.to_string(), "Xcat dog Xcat");
    assert_eq!(ed.active_buffer().point, 13);
    assert_eq!(ed.echo_msg.as_deref(), Some("Replaced 2 occurrence(s)"));

    ed.handle_key(KeyStroke::ctrl('/'));
    assert_eq!(ed.active_buffer().text.to_string(), "cat dog cat");
    assert_eq!(ed.active_buffer().point, 3);
}

#[test]
fn rust_regex_syntax_in_isearch_and_query_replace() {
    // Rust regex features not valid in Emacs regexp syntax: inline (?i),
    // \\d, and named groups with ${name} replacement.
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("abc 42 xyz 7");
    ed.active_buffer_mut().point = 0;

    ed.handle_key(KeyStroke::ctrl_meta('s'));
    type_str(&mut ed, "\\d+");
    let matches = ed.isearch.as_ref().unwrap().matches.clone();
    assert_eq!(matches, vec![(4, 6), (11, 12)]);
    ed.handle_key(KeyStroke::ctrl('g'));

    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("Code 123 and code 456");
    ed.active_buffer_mut().point = 0;
    ed.handle_key(KeyStroke::ctrl_meta('%'));
    type_str(&mut ed, "(?i)code (?P<num>\\d+)\n");
    type_str(&mut ed, "${num}!\n");
    assert!(ed.query_replace.is_some());
    ed.handle_key(KeyStroke::char('!'));
    assert_eq!(ed.active_buffer().text.to_string(), "123! and 456!");
    assert_eq!(ed.echo_msg.as_deref(), Some("Replaced 2 occurrence(s)"));
}
