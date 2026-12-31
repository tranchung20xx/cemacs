use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use cemacs::commands;
use cemacs::compile::{CompilationState, parse_diagnostic_line};
use cemacs::display::{Color, Renderer};
use cemacs::editor::Editor;
use cemacs::modes::ModeId;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_render_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn compilation_lines_are_colored_and_locations_underlined() {
    let lines = [
        "src/main.rs:12:5: error: bad",
        "foo.c:3:2: warning: unused",
        "lib.rs:1:1: note: info",
        "src/main.rs:4:this has error in content",
        "after",
    ];
    let content = lines.join("\n");
    let dir = PathBuf::from("/proj");
    let mut state = CompilationState::new("build".into(), dir.clone());
    for (idx, line) in lines.iter().enumerate() {
        if let Some(err) = parse_diagnostic_line(line, idx, &dir) {
            state.errors.push(err);
        }
    }

    let mut ed = Editor::new(60, 10);
    ed.show_line_numbers = false;
    let id = ed.get_or_create_special_buffer("*compilation*", ModeId::Compilation, &content);
    ed.switch_active_window_to_buffer(id);
    ed.compilation = Some(state);
    let end = {
        let buf = ed.active_buffer_mut();
        let end = buf.text.line_start(5);
        buf.point = end;
        end
    };
    let _ = end;

    let mut renderer = Renderer::new(60, 10);
    let frame = renderer.render(&mut ed);
    let theme = ed.theme;
    let cell = |x: usize, y: usize| frame.cells[y * 60 + x];

    // File path: dir color, bold, underlined; line/column: number color.
    assert_eq!(cell(0, 0).fg, theme.dir_fg);
    assert!(cell(0, 0).bold);
    assert!(cell(0, 0).underline);
    assert_eq!(cell(10, 0).fg, theme.dir_fg); // last 's' of src/main.rs
    assert_eq!(cell(12, 0).fg, theme.number_fg); // line number '1'
    assert_eq!(cell(15, 0).fg, theme.number_fg); // column '5'
    assert!(cell(15, 0).underline);
    assert!(!cell(16, 0).underline);
    // Severity keyword is bold in the kind color; message text stays default.
    assert_eq!(cell(18, 0).fg, theme.error_fg);
    assert!(cell(18, 0).bold);
    assert_eq!(cell(25, 0).fg, theme.fg); // "bad"

    assert_eq!(cell(0, 1).fg, theme.dir_fg);
    assert_eq!(cell(6, 1).fg, theme.number_fg); // line 3
    assert_eq!(cell(8, 1).fg, theme.number_fg); // col 2
    assert!(cell(8, 1).underline);
    assert!(!cell(9, 1).underline);
    assert_eq!(cell(9, 1).fg, theme.fg);
    assert_eq!(cell(11, 1).fg, theme.warning_fg); // warning
    assert!(cell(11, 1).bold);
    assert_eq!(cell(20, 1).fg, theme.fg); // "unused"

    assert_eq!(cell(0, 2).fg, theme.dir_fg);
    assert_eq!(cell(7, 2).fg, theme.number_fg); // line 1
    assert_eq!(cell(9, 2).fg, theme.number_fg); // col 1
    assert!(cell(9, 2).underline);
    assert!(!cell(10, 2).underline);
    assert_eq!(cell(10, 2).fg, theme.fg);
    assert_eq!(cell(12, 2).fg, theme.note_fg); // note
    assert!(cell(12, 2).bold);
    assert_eq!(cell(18, 2).fg, theme.fg); // "info"

    // Grep-style match text containing "error" is not a severity marker.
    assert_eq!(cell(0, 3).fg, theme.dir_fg);
    let err_pos = lines[3].find("error").unwrap();
    assert_eq!(cell(err_pos, 3).fg, theme.fg);
    assert!(!cell(err_pos, 3).bold);

    assert_eq!(cell(1, 5).fg, theme.fg);
    assert!(!cell(1, 5).underline);
}

#[test]
fn compilation_header_and_status_lines_are_colored() {
    let lines = [
        "-*- mode: compilation; default-directory: \"/proj\" -*-",
        "Compilation started: cargo build",
        "Compilation finished",
        "Compilation exited abnormally with code 2",
        "Grep finished with no matches",
        "error[E0308]: bad",
    ];
    let content = lines.join("\n");
    let mut ed = Editor::new(80, 12);
    ed.show_line_numbers = false;
    ed.cursor_visible = false;
    let id = ed.get_or_create_special_buffer("*compilation*", ModeId::Compilation, &content);
    ed.switch_active_window_to_buffer(id);
    ed.compilation = Some(CompilationState::new(
        "cargo build".into(),
        PathBuf::from("/proj"),
    ));

    let mut renderer = Renderer::new(80, 12);
    let frame = renderer.render(&mut ed);
    let theme = ed.theme;
    let cell = |x: usize, y: usize| frame.cells[y * 80 + x];

    assert_eq!(cell(0, 0).fg, theme.comment_fg); // -*- header
    assert_eq!(cell(0, 1).fg, theme.comment_fg); // Compilation started:
    assert_eq!(cell(21, 1).fg, theme.string_fg); // cargo build
    assert_eq!(cell(0, 2).fg, theme.type_fg); // Compilation finished
    assert!(cell(0, 2).bold);
    assert_eq!(cell(0, 3).fg, theme.error_fg); // exited abnormally
    assert!(cell(0, 3).bold);
    assert_eq!(cell(0, 4).fg, theme.warning_fg); // no matches
    assert!(cell(0, 4).bold);
    assert_eq!(cell(0, 5).fg, theme.error_fg); // leading error[...]
    assert!(cell(0, 5).bold);
    assert_eq!(cell(9, 5).fg, theme.fg); // ": bad" not severity
}

fn wait_for_compilation(ed: &mut Editor) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while ed.compilation_running() && Instant::now() < deadline {
        ed.poll_compilation();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!ed.compilation_running());
}

#[test]
fn compilation_output_ansi_colors_are_stripped_and_rendered() {
    let dir = temp_dir("ansi");
    let cmd = "printf '\\033[31mred\\033[0m plain\\n\\033[38;2;1;2;3mtc\\033[0m \\033[1;4mbu\\033[0m\\n'";
    let mut ed = Editor::new(120, 12);
    ed.show_line_numbers = false;
    ed.cursor_visible = false;
    ed.whitespace_mode = false;
    commands::start_compilation(&mut ed, cmd, &dir);
    wait_for_compilation(&mut ed);

    let text = ed.active_buffer().text.to_string();
    assert!(text.contains("red plain"), "text: {text:?}");
    assert!(text.contains("tc bu"), "text: {text:?}");
    assert!(!text.contains('\x1b'), "escape codes leaked into buffer: {text:?}");

    let red_line = text.lines().position(|l| l.contains("red plain")).unwrap();
    let tc_line = text.lines().position(|l| l.contains("tc bu")).unwrap();
    let comp = ed.compilation.as_ref().unwrap();
    // ANSI spans are stored against the stripped buffer lines.
    assert!(!comp.ansi_lines.get(&red_line).unwrap().is_empty());
    assert!(!comp.ansi_lines.get(&tc_line).unwrap().is_empty());

    let mut renderer = Renderer::new(120, 12);
    let frame = renderer.render(&mut ed);
    let theme = ed.theme;
    let cell = |x: usize, y: usize| frame.cells[y * 120 + x];
    assert_eq!(cell(0, red_line).fg, Color::rgb(0xcd, 0x00, 0x00));
    assert_eq!(cell(4, red_line).fg, theme.fg); // "plain" after reset
    assert_eq!(cell(0, tc_line).fg, Color::rgb(1, 2, 3));
    assert_eq!(cell(2, tc_line).fg, theme.fg); // space after reset
    assert_eq!(cell(3, tc_line).fg, theme.fg); // "bu" has no ANSI color
    assert!(cell(3, tc_line).bold);
    assert!(cell(3, tc_line).underline);
    assert!(cell(4, tc_line).bold);
    assert!(cell(4, tc_line).underline);

    let _ = fs::remove_dir_all(&dir);
}
