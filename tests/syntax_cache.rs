use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::display::Renderer;
use cemacs::editor::Editor;
use cemacs::modes::ModeId;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_syntax_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn long_comment_editor() -> Editor {
    let mut content = String::from("/*\n");
    for _ in 0..280 {
        content.push_str("inside\n");
    }
    content.push_str("*/\nafter\n");

    let mut ed = Editor::new(20, 8);
    ed.show_line_numbers = false;
    {
        let buf = ed.active_buffer_mut();
        buf.major_mode = ModeId::Rust;
        buf.set_content(&content);
    }
    ed
}

fn point_at_line_and_show(ed: &mut Editor, line: usize) {
    let pos = {
        let buf = ed.active_buffer_mut();
        buf.text.line_start(line)
    };
    ed.active_buffer_mut().point = pos;
    ed.ensure_active_visible();
}

fn rendered_fg(ed: &mut Editor, x: usize, y: usize) -> cemacs::display::Color {
    let mut renderer = Renderer::new(20, 8);
    let frame = renderer.render(ed);
    frame.cells[y * 20 + x].fg
}

#[test]
fn highlights_block_comment_more_than_200_lines_below_start() {
    let mut ed = long_comment_editor();
    point_at_line_and_show(&mut ed, 270);
    let comment_fg = ed.theme.comment_fg;

    // All visible rows are inside the long block comment; the cursor is at
    // column 0 of the point line, so column 1 shows the plain text color.
    for y in 0..6 {
        assert_eq!(rendered_fg(&mut ed, 1, y), comment_fg, "row {y}");
    }
}

#[test]
fn syntax_cache_invalidates_on_edit_undo_and_mode_change() {
    let mut ed = long_comment_editor();
    point_at_line_and_show(&mut ed, 270);
    let comment_fg = ed.theme.comment_fg;
    let default_fg = ed.theme.fg;
    assert_eq!(rendered_fg(&mut ed, 1, 3), comment_fg);

    // Close the comment earlier in the buffer.
    let close_pos = {
        let buf = ed.active_buffer_mut();
        buf.text.line_start(260)
    };
    {
        let buf = ed.active_buffer_mut();
        buf.point = close_pos;
        buf.insert_at_point("*/", false);
    }
    point_at_line_and_show(&mut ed, 270);
    assert_eq!(rendered_fg(&mut ed, 1, 3), default_fg);

    // Undo reopens the comment and clears stale cached states.
    {
        let buf = ed.active_buffer_mut();
        assert!(buf.undo());
    }
    point_at_line_and_show(&mut ed, 270);
    assert_eq!(rendered_fg(&mut ed, 1, 3), comment_fg);

    // Changing the major mode must not reuse cached syntect syntax state.
    ed.active_buffer_mut().major_mode = ModeId::Fundamental;
    assert_eq!(rendered_fg(&mut ed, 1, 3), default_fg);
}

#[test]
fn save_as_mode_change_invalidates_syntax_cache() {
    use cemacs::buffer::{Buffer, BufferId};
    use cemacs::modes::ModeId;

    let dir = temp_dir("save_as_mode");
    let py_path = dir.join("script.py");
    let mut buf = Buffer::new(BufferId(99), "test");
    buf.set_major_mode(ModeId::Rust);
    buf.set_content("def f(): pass");
    let rust_spans = buf.syntax_spans_at(0).to_vec();
    assert!(
        !rust_spans
            .iter()
            .any(|s| s.kind == cemacs::modes::TokenKind::Keyword
                && buf.text.slice(s.start, s.end) == "def")
    );

    buf.save_to(&py_path).unwrap();
    assert_eq!(buf.major_mode, ModeId::Python);
    let py_spans = buf.syntax_spans_at(0).to_vec();
    assert!(
        py_spans
            .iter()
            .any(|s| s.kind == cemacs::modes::TokenKind::Keyword
                && buf.text.slice(s.start, s.end) == "def")
    );

    buf.set_major_mode(ModeId::Rust);
    let back = buf.syntax_spans_at(0).to_vec();
    assert!(
        !back
            .iter()
            .any(|s| s.kind == cemacs::modes::TokenKind::Keyword
                && buf.text.slice(s.start, s.end) == "def")
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn checkpoint_cache_recovers_across_edit_and_checkpoint_boundaries() {
    use cemacs::buffer::{Buffer, BufferId, SYNTAX_CHECKPOINT_INTERVAL};
    use cemacs::modes::ModeId;

    let mut content = String::new();
    for i in 0..(SYNTAX_CHECKPOINT_INTERVAL * 3 + 10) {
        match i {
            0..=20 => content.push_str(&format!("let v{i} = \"日\";\n")),
            21..=24 => content.push_str("/* block start\n"),
            25..=28 => content.push_str("inside comment\n"),
            29..=32 => content.push_str("*/\n"),
            _ => content.push_str(&format!("fn f{i}() {{ let x = {i}; }}\n")),
        }
    }

    let mut buf = Buffer::new(BufferId(1), "test");
    buf.set_major_mode(ModeId::Rust);
    buf.set_content(&content);
    let last = buf.text.line_count().saturating_sub(1);
    for line in 0..=last {
        buf.syntax_spans_at(line);
    }

    let target = SYNTAX_CHECKPOINT_INTERVAL * 2 + 5;
    let before = buf.syntax_spans_at(target).to_vec();

    // Edit before the target line (inside the first checkpoint interval).
    let edit_pos = buf.text.line_start(10);
    buf.insert(edit_pos, "/*", false);
    let edited = buf.syntax_spans_at(target).to_vec();

    let mut fresh = Buffer::new(BufferId(2), "fresh");
    fresh.set_major_mode(ModeId::Rust);
    fresh.set_content(&buf.text.to_string());
    let expected = fresh.syntax_spans_at(target).to_vec();
    assert_eq!(edited, expected);
    assert_ne!(edited, before);

    // Edit after the checkpoint containing `target`; cached earlier lines stay valid
    // while the invalidated suffix must match a fresh parse.
    let edit_pos2 = buf.text.line_start(target + 2);
    buf.insert(edit_pos2, "/*", false);
    let after_edit = buf.syntax_spans_at(last.min(buf.text.line_count() - 1)).to_vec();
    let mut fresh2 = Buffer::new(BufferId(3), "fresh2");
    fresh2.set_major_mode(ModeId::Rust);
    fresh2.set_content(&buf.text.to_string());
    let expected_last = fresh2
        .syntax_spans_at(last.min(buf.text.line_count() - 1))
        .to_vec();
    assert_eq!(after_edit, expected_last);
}
