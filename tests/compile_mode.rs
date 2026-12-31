use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use cemacs::commands;
use cemacs::compile::{CompilationMsg, ErrorKind, parse_diagnostic_line, spawn_compilation};
use cemacs::editor::Editor;
use cemacs::keymap::{CommandId, Key, KeyStroke};
use cemacs::modes::ModeId;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("cemacs_comp_{label}_{}_{}", std::process::id(), n));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn parse_rustc_gcc_and_python_diagnostics() {
    let base = PathBuf::from("/proj");

    let rustc = parse_diagnostic_line("  --> src/main.rs:12:5", 4, &base).unwrap();
    assert_eq!(rustc.file, PathBuf::from("/proj/src/main.rs"));
    assert_eq!(rustc.line, 12);
    assert_eq!(rustc.col, 5);
    assert_eq!(rustc.kind, ErrorKind::Error);

    let gcc = parse_diagnostic_line("foo.c:7:3: warning: unused variable", 8, &base).unwrap();
    assert_eq!(gcc.file, PathBuf::from("/proj/foo.c"));
    assert_eq!(gcc.line, 7);
    assert_eq!(gcc.col, 3);
    assert_eq!(gcc.kind, ErrorKind::Warning);

    let py = parse_diagnostic_line("  File \"app.py\", line 19, in main", 10, &base).unwrap();
    assert_eq!(py.file, PathBuf::from("/proj/app.py"));
    assert_eq!(py.line, 19);
    assert_eq!(py.col, 1);
}

#[test]
fn parse_grep_and_rg_output() {
    let dir = temp_dir("grep_parse");
    fs::write(dir.join("Makefile"), "all:\n\techo hi\n").unwrap();
    fs::write(dir.join("src.rs"), "fn main() {}\n").unwrap();

    // grep -rn: file:line:content (colons in content are preserved, col = 1)
    let grep = parse_diagnostic_line("src.rs:3:fn main() { let x = y: z; }", 1, &dir).unwrap();
    assert_eq!(grep.file, dir.join("src.rs"));
    assert_eq!(grep.line, 3);
    assert_eq!(grep.col, 1);

    // extensionless file that exists relative to base dir
    let make = parse_diagnostic_line("Makefile:2:\techo hi", 2, &dir).unwrap();
    assert_eq!(make.file, dir.join("Makefile"));
    assert_eq!(make.line, 2);
    assert_eq!(make.col, 1);

    // rg --column: file:line:col:content
    let rg_col = parse_diagnostic_line("src.rs:3:12:fn main() {}", 3, &dir).unwrap();
    assert_eq!(rg_col.line, 3);
    assert_eq!(rg_col.col, 12);

    // absolute path without extension and content starting with digits
    let abs = parse_diagnostic_line("/noext/file:7:10: something", 4, &dir).unwrap();
    assert_eq!(abs.file, PathBuf::from("/noext/file"));
    assert_eq!(abs.line, 7);
    assert_eq!(abs.col, 10);

    // generic non-diagnostic lines still rejected
    assert!(parse_diagnostic_line("Compiling foo: not a location", 5, &dir).is_none());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn parse_panic_stack_parenthesized_cmake_and_shell_diagnostics() {
    let base = PathBuf::from("/proj");

    let panic_new = parse_diagnostic_line(
        "thread 'main' panicked at src/main.rs:5:5:",
        1,
        &base,
    )
    .unwrap();
    assert_eq!(panic_new.file, base.join("src/main.rs"));
    assert_eq!((panic_new.line, panic_new.col), (5, 5));

    let panic_old = parse_diagnostic_line(
        "thread 'main' panicked at 'boom', src/lib.rs:10:2",
        2,
        &base,
    )
    .unwrap();
    assert_eq!(panic_old.file, base.join("src/lib.rs"));
    assert_eq!((panic_old.line, panic_old.col), (10, 2));

    let java = parse_diagnostic_line(
        "    at com.foo.Bar.baz(Bar.java:42)",
        3,
        &base,
    )
    .unwrap();
    assert_eq!(java.file, base.join("Bar.java"));
    assert_eq!((java.line, java.col), (42, 1));

    let ts_stack = parse_diagnostic_line(
        "    at fn (src/app.ts:10:5)",
        4,
        &base,
    )
    .unwrap();
    assert_eq!(ts_stack.file, base.join("src/app.ts"));
    assert_eq!((ts_stack.line, ts_stack.col), (10, 5));

    let at_plain = parse_diagnostic_line("at src/app.ts:10:5", 5, &base).unwrap();
    assert_eq!(at_plain.file, base.join("src/app.ts"));
    assert_eq!((at_plain.line, at_plain.col), (10, 5));

    let ts_paren = parse_diagnostic_line(
        "src/app.ts(10,5): error TS2322: bad type",
        6,
        &base,
    )
    .unwrap();
    assert_eq!(ts_paren.file, base.join("src/app.ts"));
    assert_eq!((ts_paren.line, ts_paren.col), (10, 5));
    assert_eq!(ts_paren.kind, ErrorKind::Error);

    let msvc = parse_diagnostic_line(
        "C:\\src\\app.c(7): error C2065: undeclared",
        7,
        &base,
    )
    .unwrap();
    assert_eq!(msvc.file, PathBuf::from("C:\\src\\app.c"));
    assert_eq!((msvc.line, msvc.col), (7, 1));
    assert_eq!(msvc.kind, ErrorKind::Error);

    let cmake = parse_diagnostic_line(
        "CMake Error at cmake/modules/Foo.cmake:12 (message):",
        8,
        &base,
    )
    .unwrap();
    assert_eq!(cmake.file, base.join("cmake/modules/Foo.cmake"));
    assert_eq!(cmake.line, 12);

    let shell = parse_diagnostic_line(
        "./build.sh: line 12: foo: command not found",
        9,
        &base,
    )
    .unwrap();
    assert!(shell.file.ends_with("build.sh"));
    assert_eq!(shell.line, 12);

    assert!(parse_diagnostic_line("Compiling foo: not a location", 10, &base).is_none());
    assert!(parse_diagnostic_line("error: could not compile `x`", 11, &base).is_none());
}

#[test]
fn parse_quoted_and_windows_paths() {
    let base = PathBuf::from("/proj");
    let quoted =
        parse_diagnostic_line("\"path with spaces.rs\":12:3: error: bad", 4, &base).unwrap();
    assert_eq!(quoted.file, base.join("path with spaces.rs"));
    assert_eq!(quoted.line, 12);
    assert_eq!(quoted.col, 3);

    let win = parse_diagnostic_line("C:\\dir\\file.rs:9:5: error: bad", 4, &base).unwrap();
    assert_eq!(win.file, PathBuf::from("C:\\dir\\file.rs"));
    assert_eq!(win.line, 9);
    assert_eq!(win.col, 5);
}

#[test]
fn compilation_streams_output_and_jumps_to_error() {
    let dir = temp_dir("stream");
    let src = dir.join("demo.rs");
    fs::write(&src, "line1\nline2\nline3\nline4\n").unwrap();

    let mut ed = Editor::new(100, 30);
    let cmd = "printf 'demo.rs:3:2: error: oops\\n'";
    commands::start_compilation(&mut ed, cmd, &dir);
    assert_eq!(ed.active_buffer().major_mode, ModeId::Compilation);

    let deadline = Instant::now() + Duration::from_secs(5);
    while ed.compilation_running() && Instant::now() < deadline {
        ed.poll_compilation();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!ed.compilation_running());
    assert!(ed.active_buffer().text.to_string().contains("Compilation finished"));
    assert_eq!(ed.compilation.as_ref().unwrap().errors.len(), 1);

    // M-g n jumps to demo.rs line 3, col 2.
    ed.handle_key(KeyStroke::meta('g'));
    ed.handle_key(KeyStroke::char('n'));
    assert_eq!(ed.active_buffer().path.as_deref(), Some(src.as_path()));
    let (line, col) = {
        let buf = ed.active_buffer_mut();
        buf.text.byte_to_line_col(buf.point)
    };
    assert_eq!((line + 1, col + 1), (3, 2));

    // Recompile re-runs the previous command.
    ed.execute_command(CommandId::Recompile, None);
    let deadline = Instant::now() + Duration::from_secs(5);
    while ed.compilation_running() && Instant::now() < deadline {
        ed.poll_compilation();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!ed.compilation_running());
    assert_eq!(ed.active_buffer().major_mode, ModeId::Compilation);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn compilation_navigation_keys_stay_in_buffer_and_ret_jumps_to_source() {
    let dir = temp_dir("nav");
    let src = dir.join("demo.rs");
    fs::write(&src, "line1\nline2\nline3\nline4\nline5\n").unwrap();

    let mut ed = Editor::new(100, 30);
    let cmd = "printf 'demo.rs:2:3: error: first\\ndemo.rs:4:2: error: second\\n'";
    commands::start_compilation(&mut ed, cmd, &dir);
    let deadline = Instant::now() + Duration::from_secs(5);
    while ed.compilation_running() && Instant::now() < deadline {
        ed.poll_compilation();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!ed.compilation_running());
    let errors = ed.compilation.as_ref().unwrap().errors.clone();
    assert_eq!(errors.len(), 2);

    let point_for_line = |ed: &mut Editor, line: usize| {
        let buf = ed.active_buffer_mut();
        buf.text.line_col_to_byte(line, 0)
    };
    let expected0 = point_for_line(&mut ed, errors[0].buf_line);
    let expected1 = point_for_line(&mut ed, errors[1].buf_line);
    assert_ne!(expected0, expected1);

    // Single 'n' moves point within the compilation buffer, wrapping around.
    ed.handle_key(KeyStroke::char('n'));
    assert_eq!(ed.active_buffer().name, "*compilation*");
    assert_eq!(ed.active_buffer().major_mode, ModeId::Compilation);
    assert_eq!(ed.compilation.as_ref().unwrap().current_error, Some(0));
    assert_eq!(ed.active_buffer().point, expected0);

    ed.handle_key(KeyStroke::char('n'));
    assert_eq!(ed.active_buffer().name, "*compilation*");
    assert_eq!(ed.active_buffer().major_mode, ModeId::Compilation);
    assert_eq!(ed.compilation.as_ref().unwrap().current_error, Some(1));
    assert_eq!(ed.active_buffer().point, expected1);

    ed.handle_key(KeyStroke::char('n'));
    assert_eq!(ed.active_buffer().name, "*compilation*");
    assert_eq!(ed.compilation.as_ref().unwrap().current_error, Some(0));
    assert_eq!(ed.active_buffer().point, expected0);

    // 'p' moves backward and wraps around too.
    ed.handle_key(KeyStroke::char('p'));
    assert_eq!(ed.active_buffer().name, "*compilation*");
    assert_eq!(ed.active_buffer().major_mode, ModeId::Compilation);
    assert_eq!(ed.compilation.as_ref().unwrap().current_error, Some(1));
    assert_eq!(ed.active_buffer().point, expected1);

    // RET on the current error line still jumps to the source location.
    ed.handle_key(KeyStroke::char('p'));
    assert_eq!(ed.active_buffer().point, expected0);
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert_eq!(ed.active_buffer().path.as_deref(), Some(src.as_path()));
    let (line, col) = {
        let buf = ed.active_buffer_mut();
        buf.text.byte_to_line_col(buf.point)
    };
    assert_eq!((line + 1, col + 1), (2, 3));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn meta_g_n_still_jumps_to_source_location() {
    let dir = temp_dir("meta_gn");
    let src = dir.join("demo.rs");
    fs::write(&src, "line1\nline2\nline3\nline4\nline5\n").unwrap();

    let mut ed = Editor::new(100, 30);
    let cmd = "printf 'demo.rs:4:2: error: oops\\n'";
    commands::start_compilation(&mut ed, cmd, &dir);
    let deadline = Instant::now() + Duration::from_secs(5);
    while ed.compilation_running() && Instant::now() < deadline {
        ed.poll_compilation();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!ed.compilation_running());

    ed.handle_key(KeyStroke::meta('g'));
    ed.handle_key(KeyStroke::char('n'));
    assert_eq!(ed.active_buffer().path.as_deref(), Some(src.as_path()));
    let (line, col) = {
        let buf = ed.active_buffer_mut();
        buf.text.byte_to_line_col(buf.point)
    };
    assert_eq!((line + 1, col + 1), (4, 2));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn generated_special_buffers_do_not_end_with_newline() {
    let dir = temp_dir("no_newline");
    let src = dir.join("demo.rs");
    fs::write(&src, "line1\nline2\nline3\n").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.execute_command(CommandId::DescribeMode, None);
    let help = ed
        .buffers
        .iter()
        .find(|b| b.name == "*Help*")
        .unwrap()
        .text
        .to_string();
    assert!(help.contains("mode"));
    assert!(!help.ends_with('\n'));

    ed.execute_command(CommandId::ListBuffers, None);
    let buffer_list = ed
        .buffers
        .iter()
        .find(|b| b.name == "*Buffer List*")
        .unwrap()
        .text
        .to_string();
    assert!(buffer_list.contains("*Help*"));
    assert!(!buffer_list.ends_with('\n'));

    // Compilation header, streamed output, and finish status leave no suffix newline.
    let cmd = "printf 'demo.rs:2:3: error: first\\ndemo.rs:3:1: warning: second\\n'";
    commands::start_compilation(&mut ed, cmd, &dir);
    assert!(!ed.active_buffer().text.to_string().ends_with('\n'));
    let deadline = Instant::now() + Duration::from_secs(5);
    while ed.compilation_running() && Instant::now() < deadline {
        ed.poll_compilation();
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!ed.compilation_running());
    let compilation = ed.active_buffer().text.to_string();
    assert!(compilation.contains("demo.rs:2:3: error: first"));
    assert!(compilation.contains("demo.rs:3:1: warning: second"));
    assert!(compilation.contains("Compilation finished"));
    assert!(!compilation.ends_with('\n'));

    // Kill also leaves no trailing newline.
    commands::start_compilation(&mut ed, "sleep 5", &dir);
    ed.execute_command(CommandId::KillCompilation, None);
    let killed = ed.active_buffer().text.to_string();
    assert!(killed.contains("Compilation killed"));
    assert!(!killed.ends_with('\n'));

    // Spawn error leaves no trailing newline.
    let missing = dir.join("does_not_exist");
    commands::start_compilation(&mut ed, "true", &missing);
    let spawn_err = ed.active_buffer().text.to_string();
    assert!(spawn_err.contains("Compilation error"));
    assert!(!spawn_err.ends_with('\n'));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn wdired_save_ctrl_x_ctrl_s_and_abort_ctrl_c_esc() {
    let dir = temp_dir("wdired_keys");
    fs::write(dir.join("old.txt"), "data").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_directory(&dir).unwrap();

    // Enter wdired, edit name, commit with C-x C-s.
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('q'));
    let edited = ed
        .active_buffer()
        .text
        .to_string()
        .replace("old.txt", "new.txt");
    ed.active_buffer_mut().set_content(&edited);
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('s'));

    assert_eq!(ed.active_buffer().major_mode, ModeId::Dired);
    assert!(dir.join("new.txt").exists());
    assert!(!dir.join("old.txt").exists());

    // Enter wdired again, corrupt text, abort with C-c ESC.
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('q'));
    ed.active_buffer_mut().insert(0, "junk", false);
    ed.handle_key(KeyStroke::ctrl('c'));
    ed.handle_key(KeyStroke::new(false, false, false, Key::Esc));

    assert_eq!(ed.active_buffer().major_mode, ModeId::Dired);
    assert!(!ed.active_buffer().text.to_string().starts_with("junk"));
    assert!(dir.join("new.txt").exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn fido_ctrl_s_ctrl_r_and_ret_apply() {
    let mut ed = Editor::new(100, 30);
    ed.handle_key(KeyStroke::meta('x'));
    for c in "dired".chars() {
        ed.handle_key(KeyStroke::char(c));
    }
    let first = ed.minibuffer.as_ref().unwrap().selected().unwrap().value.clone();
    ed.handle_key(KeyStroke::ctrl('s'));
    let second = ed.minibuffer.as_ref().unwrap().selected().unwrap().value.clone();
    assert_ne!(first, second);
    ed.handle_key(KeyStroke::ctrl('r'));
    assert_eq!(ed.minibuffer.as_ref().unwrap().selected().unwrap().value, first);
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert_eq!(
        ed.minibuffer.as_ref().unwrap().mode,
        cemacs::minibuffer::MinibufferMode::DiredDir
    );
}

#[test]
fn diagnostic_parser_records_location_spans() {
    let base = PathBuf::from("/proj");
    let rustc = parse_diagnostic_line("  --> src/main.rs:12:5", 0, &base).unwrap();
    assert_eq!(rustc.span, (6, 22));
    let gcc = parse_diagnostic_line("foo.c:7:3: warning: unused", 0, &base).unwrap();
    assert_eq!(gcc.span, (0, 9));
    let py = parse_diagnostic_line("  File \"app.py\", line 19, in main", 0, &base).unwrap();
    assert_eq!(&"  File \"app.py\", line 19"[py.span.0..py.span.1], "File \"app.py\", line 19");
}


#[test]
fn compilation_merges_stdout_stderr_in_order_and_survives_invalid_utf8() {
    let dir = temp_dir("merged");
    let cmd = r#"i=0; while [ $i -lt 30 ]; do printf 'out%s\n' "$i"; printf 'err%s\n' "$i" >&2; i=$((i+1)); done; printf 'bad\377\376bytes\n'"#;
    let proc = spawn_compilation(cmd, &dir).unwrap();
    let mut lines = Vec::new();
    let mut finished = false;
    let deadline = Instant::now() + Duration::from_secs(5);
    while !finished && Instant::now() < deadline {
        match proc.rx.recv_timeout(Duration::from_millis(200)) {
            Ok(CompilationMsg::Line(line)) => lines.push(line),
            Ok(CompilationMsg::Finished(_)) => finished = true,
            Ok(CompilationMsg::SpawnError(e)) => panic!("spawn error: {e}"),
            Err(_) => {}
        }
    }
    assert!(finished, "compilation did not finish");
    let mut expected = Vec::new();
    for i in 0..30 {
        expected.push(format!("out{i}"));
        expected.push(format!("err{i}"));
    }
    expected.push("bad\u{FFFD}\u{FFFD}bytes".to_string());
    assert_eq!(lines, expected);
    let _ = fs::remove_dir_all(&dir);
}
