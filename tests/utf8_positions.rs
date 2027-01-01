mod common;
use common::type_str;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::buffer::str_byte_to_char;
use cemacs::compile::parse_diagnostic_line;
use cemacs::completion::context_at;
use cemacs::editor::Editor;
use cemacs::ffap::token_at;
use cemacs::indent::indentation_for_newline;
use cemacs::keymap::{CommandId, KeyStroke};
use cemacs::minibuffer::{Minibuffer, MinibufferMode};
use cemacs::modes::ModeId;
use cemacs::snippet::insert_body;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_utf8_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn char_slice(s: &str, start: usize, end: usize) -> String {
    s.chars().skip(start).take(end.saturating_sub(start)).collect()
}

#[test]
fn marks_pins_and_undo_use_char_offsets() {
    let mut ed = Editor::new(80, 24);
    let buf = ed.active_buffer_mut();
    buf.set_content("aé日\nb");
    assert_eq!(buf.text.len_chars(), 5);
    buf.point = 3;
    let pin = buf.alloc_pin(3);
    buf.set_mark(1);
    let mark = buf.mark;
    buf.insert(1, "🌍", false);
    assert_eq!(buf.text.to_string(), "a🌍é日\nb");
    assert_eq!(buf.pin(pin), 4);
    assert_eq!(buf.mark, mark.map(|m| m + 1));
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "aé日\nb");
    assert_eq!(buf.pin(pin), 3);
    assert_eq!(buf.mark, Some(1));
}

#[test]
fn isearch_matches_use_char_offsets() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("a日b日");
    ed.active_buffer_mut().point = 0;

    ed.handle_key(KeyStroke::ctrl('s'));
    type_str(&mut ed, "日");
    assert_eq!(ed.active_buffer().point, 2);
    assert_eq!(
        ed.isearch.as_ref().and_then(|s| s.current_match()),
        Some((1, 2))
    );

    ed.handle_key(KeyStroke::ctrl('s'));
    assert_eq!(ed.active_buffer().point, 4);
    assert_eq!(
        ed.isearch.as_ref().and_then(|s| s.current_match()),
        Some((3, 4))
    );
    ed.handle_key(KeyStroke::ctrl('g'));
}

#[test]
fn query_replace_unicode_match_offsets() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("日 日本");
    ed.active_buffer_mut().point = 0;
    ed.handle_key(KeyStroke::ctrl_meta('%'));
    type_str(&mut ed, "日+\n");
    type_str(&mut ed, "X\n");
    assert_eq!(
        ed.query_replace.as_ref().and_then(|q| q.current),
        Some((0, 1))
    );
    ed.handle_key(KeyStroke::char('y'));
    assert_eq!(ed.active_buffer().text.to_string(), "X 日本");
    assert_eq!(
        ed.query_replace.as_ref().and_then(|q| q.current),
        Some((2, 3))
    );
    ed.handle_key(KeyStroke::char('n'));
}

#[test]
fn minibuffer_movement_and_editing_use_chars() {
    let mut mini = Minibuffer::new(MinibufferMode::FindFile, "Find: ", "日aé");
    assert_eq!(mini.point, 3);
    mini.backward_char();
    assert_eq!(mini.point, 2);
    mini.forward_char();
    assert_eq!(mini.point, 3);
    mini.forward_char();
    mini.delete_backward();
    assert_eq!(mini.value(), "日a");
    assert_eq!(mini.point, 2);
    mini.insert_str("🌍");
    assert_eq!(mini.value(), "日a🌍");
    assert_eq!(mini.point, 3);
    mini.beginning_of_line();
    mini.forward_char();
    assert_eq!(mini.point, 1);
    let killed = mini.kill_to_end();
    assert_eq!(killed, "a🌍");
    assert_eq!(mini.value(), "日");
    assert_eq!(mini.point, 1);
}

#[test]
fn completion_context_and_snippet_positions_use_chars() {
    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("日本語");
        buf.point = 3;
    }
    let ctx = {
        let buf = ed.active_buffer_mut();
        context_at(buf, buf.point).unwrap()
    };
    assert_eq!(ctx.start, 0);
    assert_eq!(ctx.prefix, "日本語");

    let mut ed = Editor::new(80, 24);
    let buf = ed.active_buffer_mut();
    buf.set_content("日");
    buf.point = 1;
    assert!(insert_body(buf, "日本\né"));
    assert_eq!(buf.text.to_string(), "日日本\né");
    assert_eq!(buf.point, "日日本\né".chars().count());
}

#[test]
fn ffap_and_indent_take_char_offsets() {
    let token = "é/日本.rs";
    assert_eq!(token_at(token, 4).as_deref(), Some(token));
    assert_eq!(
        indentation_for_newline(ModeId::Rust, "日本 {", 4, 4, false),
        "    "
    );
}

#[test]
fn compile_diagnostic_spans_are_char_offsets() {
    let line = "  é/src/日本.rs:12:3: error: メッセージ";
    let err = parse_diagnostic_line(line, 7, Path::new("/tmp")).unwrap();
    assert_eq!(char_slice(line, err.path_span.0, err.path_span.1), "é/src/日本.rs");
    assert_eq!(char_slice(line, err.line_span.0, err.line_span.1), "12");
    assert_eq!(
        char_slice(
            line,
            err.col_span.unwrap().0,
            err.col_span.unwrap().1
        ),
        "3"
    );
    assert!(err.span.0 < err.span.1);
    assert_eq!(err.span.0, line.chars().take(2).count());
    let error_byte = line.find("error").unwrap();
    let error_char = line[..error_byte].chars().count();
    assert_eq!(str_byte_to_char(line, error_byte), error_char);
}

#[test]
fn dired_and_wdired_unicode_filename_commit() {
    let dir = temp_dir("dired");
    fs::write(dir.join("日本語.txt"), "x").unwrap();

    let mut ed = Editor::new(120, 40);
    ed.dired_jump_to_entry(&dir, Some("日本語.txt")).unwrap();
    {
        let buf = ed.active_buffer();
        let pt = buf.point;
        assert_eq!(buf.text.slice(pt, pt + "日本語.txt".chars().count()), "日本語.txt");
    }

    ed.execute_command(CommandId::WdiredChangeToWdiredMode, None);
    let line = ed
        .active_buffer()
        .dired
        .as_ref()
        .unwrap()
        .entries
        .iter()
        .position(|e| e.name == "日本語.txt")
        .unwrap()
        + cemacs::dired::HEADER_LINES;
    {
        let buf = ed.active_buffer_mut();
        let (s, e) = buf.text.line_range(line);
        let text = buf.text.slice(s, e);
        let col = cemacs::dired::entry_name_col(&text).unwrap();
        let old_len = "日本語.txt".chars().count();
        buf.delete(s + col, s + col + old_len);
        buf.insert(s + col, "新規.txt", false);
    }
    ed.execute_command(CommandId::WdiredFinishEdit, None);
    assert!(!dir.join("日本語.txt").exists());
    assert!(dir.join("新規.txt").exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn vertical_motion_preserves_unicode_visual_column() {
    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("ééx\n日本");
        buf.point = 3;
    }
    ed.handle_key(KeyStroke::ctrl('n'));
    let line1 = {
        let buf = ed.active_buffer_mut();
        buf.text.line_start(1)
    };
    assert_eq!(ed.active_buffer().point, line1 + 2);
    ed.handle_key(KeyStroke::ctrl('p'));
    assert_eq!(ed.active_buffer().point, 3);
}

#[test]
fn comment_dwim_offsets_are_chars() {
    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.major_mode = ModeId::Rust;
        buf.set_content("  é");
        buf.point = 3;
    }
    ed.execute_command(CommandId::CommentDwiM, None);
    assert_eq!(ed.active_buffer().text.to_string(), "  // é");
    ed.execute_command(CommandId::CommentDwiM, None);
    assert_eq!(ed.active_buffer().text.to_string(), "  é");
}

#[test]
fn ansi_spans_use_char_offsets_with_utf8() {
    use cemacs::ansi::{AnsiStyle, parse_ansi_line};
    let mut state = AnsiStyle::default();
    let (text, spans) = parse_ansi_line("\x1b[31m日本\x1b[0m é", &mut state);
    assert_eq!(text, "日本 é");
    assert_eq!(spans.len(), 1);
    assert_eq!((spans[0].start, spans[0].end), (0, 2));
    assert_eq!(spans[0].style.fg, Some(cemacs::display::Color::rgb(0xcd, 0, 0)));
}

#[test]
fn buffer_list_resolves_unicode_buffer_names() {
    let dir = temp_dir("buflist");
    let file = dir.join("日本.txt");
    fs::write(&file, "hello").unwrap();
    let mut ed = Editor::new(120, 40);
    ed.open_file(&file).unwrap();
    ed.execute_command(CommandId::ListBuffers, None);
    assert_eq!(ed.active_buffer().name, "*Buffer List*");

    let line = ed
        .active_buffer_mut()
        .text
        .to_string()
        .lines()
        .position(|l| l.contains("日本.txt"))
        .expect("buffer list contains file");
    {
        let buf = ed.active_buffer_mut();
        let start = buf.text.line_start(line);
        buf.point = start;
    }
    ed.execute_command(CommandId::BufferListOpen, None);
    assert_eq!(ed.active_buffer().name, "日本.txt");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn search_states_convert_multibyte_offsets_and_follow_edits() {
    use cemacs::search::{ISearchState, QueryReplaceState, SearchDir};
    let mut is = ISearchState::new(SearchDir::Forward, true, 0, 0);
    is.query = "(日本)+".to_string();
    let text = "x日本日本y";
    assert_eq!(is.recompute(text, 0, true), Some(5));
    assert_eq!(is.current_match(), Some((1, 5)));
    assert_eq!(is.matches, vec![(1, 5)]);

    // Shorter edited text must recompute without stale char offsets.
    let edited = "x日本y";
    assert_eq!(is.recompute(edited, 0, true), Some(3));
    assert_eq!(is.current_match(), Some((1, 3)));

    let mut qr = QueryReplaceState::new(true, "(日本)+".to_string(), "X".to_string());
    assert_eq!(qr.find_next(text, 0), Some((1, 5)));
    let (suffix, count) = qr.replace_all_from(text, 0).unwrap();
    assert_eq!(suffix, "xXy");
    assert_eq!(count, 1);

    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("x日本日本y");
    ed.active_buffer_mut().point = 0;
    ed.handle_key(KeyStroke::ctrl('s'));
    type_str(&mut ed, "日本");
    assert_eq!(ed.active_buffer().point, 3);
    ed.handle_key(KeyStroke::ctrl('s'));
    assert_eq!(ed.active_buffer().point, 5);
    ed.handle_key(KeyStroke::ctrl('g'));
}

#[test]
fn repeated_utf8_edits_undo_and_keep_pins() {
    use cemacs::buffer::{Buffer, BufferId};
    let mut buf = Buffer::new(BufferId(1), "t");
    let original = "日aé\n本";
    buf.set_content(original);
    let pin = buf.alloc_pin(2);
    buf.undo.push_boundary();
    buf.insert(0, "🌍", false);
    buf.undo.push_boundary();
    buf.delete(1, 3);
    buf.undo.push_boundary();
    buf.insert(2, "é\n日", false);
    while buf.undo() {}
    assert_eq!(buf.text.to_string(), original);
    assert_eq!(buf.pin(pin), 2);
}

#[test]
fn search_snapshot_is_rebuilt_after_edit_and_undo() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("abc abc");
    ed.active_buffer_mut().point = 0;

    ed.handle_key(KeyStroke::ctrl('s'));
    type_str(&mut ed, "abc");
    assert_eq!(ed.active_buffer().point, 3);
    ed.handle_key(KeyStroke::ctrl('g'));

    // Insert at the front; the cached search snapshot must be invalidated.
    ed.active_buffer_mut().point = 0;
    ed.handle_key(KeyStroke::char('x'));
    ed.handle_key(KeyStroke::ctrl('s'));
    type_str(&mut ed, "abc");
    assert_eq!(ed.active_buffer().point, 4);
    ed.handle_key(KeyStroke::ctrl('g'));

    // Undo must invalidate the snapshot again and restore original offsets.
    ed.execute_command(CommandId::Undo, None);
    ed.active_buffer_mut().point = 0;
    ed.handle_key(KeyStroke::ctrl('s'));
    type_str(&mut ed, "abc");
    assert_eq!(ed.active_buffer().point, 3);
    ed.handle_key(KeyStroke::ctrl('g'));
}

#[test]
fn delete_trailing_whitespace_scans_utf8_and_undoes_as_one_group() {
    use cemacs::buffer::{Buffer, BufferId};
    let original = "  é  \n日本\t\t\nlast   \n\n";
    let mut buf = Buffer::new(BufferId(1), "ws");
    buf.set_content(original);
    let removed = buf.delete_trailing_whitespace();
    assert_eq!(removed, 2 + 2 + 3 + 2);
    assert_eq!(buf.text.to_string(), "  é\n日本\nlast");
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), original);
}
