use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use cemacs::commands::start_compilation;
use cemacs::completion::{candidates_for, context_at};
use cemacs::display::Renderer;
use cemacs::editor::{Editor, PrefixArg};
use cemacs::keymap::{CommandId, Key, KeyStroke};
use cemacs::minibuffer::flex_filter;

fn cpu_ticks() -> Option<(u64, u64)> {
    let stat = fs::read_to_string("/proc/self/stat").ok()?;
    let (_, rest) = stat.rsplit_once(')')?;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    Some((fields.get(11)?.parse().ok()?, fields.get(12)?.parse().ok()?))
}

fn peak_rss_kb() -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            return rest.split_whitespace().next()?.parse().ok();
        }
    }
    None
}

fn bench(label: &str, f: impl FnOnce()) -> Duration {
    let (u0, s0) = cpu_ticks().unwrap_or((0, 0));
    let t = Instant::now();
    f();
    let elapsed = t.elapsed();
    let (u1, s1) = cpu_ticks().unwrap_or((u0, s0));
    let cpu = (u1.saturating_sub(u0) + s1.saturating_sub(s0)) as f64 / 100.0;
    println!(
        "{label:<42} {elapsed:>9.3?}  cpu~{cpu:>7.3}s  {:>10.0}/s",
        f64::from(1) / elapsed.as_secs_f64().max(1e-9)
    );
    elapsed
}

fn open_editor(path: &Path, w: u16, h: u16) -> Editor {
    let mut ed = Editor::new(w, h);
    ed.show_line_numbers = true;
    ed.open_file(path).expect("open file");
    ed
}

fn warm_highlight(ed: &mut Editor) {
    let lines = ed.active_buffer().text.line_count();
    let buf = ed.active_buffer_mut();
    for line in 0..lines {
        let _ = buf.syntax_spans_at(line).len();
    }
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

fn find_word_pos(ed: &mut Editor, needle: &str) -> usize {
    let text = ed.active_buffer().text.to_string();
    let byte = text.find(needle).expect("needle");
    ed.active_buffer().text.byte_to_char(byte)
}

fn main() {
    let path = env::args()
        .nth(1)
        .or_else(|| env::var("CEMACS_BENCH_FILE").ok())
        .unwrap_or_else(|| {
            "/home/chung/opt/sqlite-amalgamation-3540100/sqlite3.c".to_string()
        });
    let path = PathBuf::from(path);
    let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    println!("file: {} ({bytes} bytes)", path.display());

    bench("open_file (Editor)", || {
        let ed = open_editor(&path, 120, 40);
        std::hint::black_box(ed.active_buffer().text.line_count());
    });

    bench("open + render first screen", || {
        let mut ed = open_editor(&path, 120, 40);
        let mut renderer = Renderer::new(120, 40);
        let mut frame = renderer.render(&mut ed);
        for _ in 0..20 {
            renderer.render_into(&mut ed, &mut frame);
        }
        std::hint::black_box(frame.cells.len());
    });

    bench("cold jump-to-end + render", || {
        let mut ed = open_editor(&path, 120, 40);
        ed.execute_command(CommandId::EndOfBuffer, None);
        let mut renderer = Renderer::new(120, 40);
        let frame = renderer.render(&mut ed);
        std::hint::black_box(frame.cells.len());
    });

    let mut warm = open_editor(&path, 120, 40);
    let lines = warm.active_buffer().text.line_count();
    bench("full syntax highlight (cold)", || {
        let buf = warm.active_buffer_mut();
        for line in 0..lines {
            std::hint::black_box(buf.syntax_spans_at(line).len());
        }
    });
    bench("full syntax highlight (warm cached)", || {
        let buf = warm.active_buffer_mut();
        for line in 0..lines {
            std::hint::black_box(buf.syntax_spans_at(line).len());
        }
    });

    // Motion (warm cache, no re-highlighting).
    bench("motion: forward-char x10000", || {
        warm.active_buffer_mut().point = 0;
        warm.execute_command(CommandId::ForwardChar, Some(PrefixArg::Numeric(10000)));
        std::hint::black_box(warm.active_buffer().point);
    });
    bench("motion: next-line x2000", || {
        warm.active_buffer_mut().point = 0;
        warm.execute_command(CommandId::NextLine, Some(PrefixArg::Numeric(2000)));
        std::hint::black_box(warm.active_buffer().point);
    });
    bench("motion: previous-line x2000", || {
        warm.execute_command(CommandId::PreviousLine, Some(PrefixArg::Numeric(2000)));
        std::hint::black_box(warm.active_buffer().point);
    });
    bench("motion: forward-word x1000", || {
        warm.active_buffer_mut().point = 0;
        warm.execute_command(CommandId::ForwardWord, Some(PrefixArg::Numeric(1000)));
        std::hint::black_box(warm.active_buffer().point);
    });
    bench("motion: backward-word x1000", || {
        warm.execute_command(CommandId::BackwardWord, Some(PrefixArg::Numeric(1000)));
        std::hint::black_box(warm.active_buffer().point);
    });
    bench("motion: forward-sexp x500", || {
        warm.active_buffer_mut().point = 0;
        warm.execute_command(CommandId::ForwardSexp, Some(PrefixArg::Numeric(500)));
        std::hint::black_box(warm.active_buffer().point);
    });
    bench("motion: forward-paragraph x500", || {
        warm.active_buffer_mut().point = 0;
        warm.execute_command(CommandId::ForwardParagraph, Some(PrefixArg::Numeric(500)));
        std::hint::black_box(warm.active_buffer().point);
    });
    bench("motion: end/begin buffer", || {
        for _ in 0..100 {
            warm.execute_command(CommandId::EndOfBuffer, None);
            warm.execute_command(CommandId::BeginningOfBuffer, None);
        }
    });

    // Editing.
    let edit_pos = find_word_pos(&mut warm, "sqlite3VdbeExec");
    bench("edit: self-insert x1000", || {
        warm.active_buffer_mut().point = edit_pos;
        for _ in 0..1000 {
            warm.handle_key(KeyStroke::char('x'));
        }
        std::hint::black_box(warm.active_buffer().point);
    });
    bench("edit: undo x1000", || {
        for _ in 0..1000 {
            warm.execute_command(CommandId::Undo, None);
        }
    });
    bench("edit: delete-char x1000", || {
        for _ in 0..1000 {
            warm.handle_key(KeyStroke::ctrl('d'));
        }
    });
    let dup_pos = find_word_pos(&mut warm, "sqlite3VdbeExec");
    bench("edit: duplicate-line x100", || {
        warm.active_buffer_mut().point = dup_pos;
        for _ in 0..100 {
            warm.execute_command(CommandId::DuplicateLine, None);
        }
    });
    bench("edit: move-line-down x100", || {
        for _ in 0..100 {
            warm.execute_command(CommandId::MoveLineDown, None);
        }
    });
    let kill_pos = find_word_pos(&mut warm, "sqlite3VdbeExec");
    bench("edit: mark+kill-region+yank x50", || {
        for _ in 0..50 {
            warm.active_buffer_mut().point = kill_pos;
            warm.handle_key(KeyStroke::ctrl(' '));
            warm.handle_key(KeyStroke::ctrl('f'));
            warm.handle_key(KeyStroke::ctrl('f'));
            warm.handle_key(KeyStroke::ctrl('w'));
            warm.handle_key(KeyStroke::ctrl('y'));
        }
    });
    bench("edit: delete-trailing-whitespace", || {
        let mut ed = open_editor(&path, 120, 40);
        let removed = ed.active_buffer_mut().delete_trailing_whitespace();
        std::hint::black_box(removed);
    });

    // Undo/redo on a large file: verify syntax cache invalidation stays local.
    let mut undo_ed = open_editor(&path, 120, 40);
    warm_highlight(&mut undo_ed);
    let undo_line = 25_000usize;
    let undo_pos = undo_ed.active_buffer().text.line_start(undo_line);
    undo_ed.active_buffer_mut().point = undo_pos;
    undo_ed.ensure_active_visible();
    let mut undo_renderer = Renderer::new(120, 40);
    let mut undo_frame = undo_renderer.render(&mut undo_ed);
    bench("undo: 500 edit/undo/redo cycles", || {
        let buf = undo_ed.active_buffer_mut();
        buf.point = undo_pos;
        for _ in 0..500 {
            buf.undo.push_boundary();
            buf.insert_at_point("x", false);
            assert!(buf.undo());
            assert!(buf.redo());
            assert!(buf.undo());
        }
    });
    bench("undo: render at point after undo (cache)", || {
        let buf = undo_ed.active_buffer_mut();
        buf.point = undo_pos;
        buf.undo.push_boundary();
        buf.insert_at_point("x", false);
        assert!(buf.undo());
        undo_ed.ensure_active_visible();
        undo_renderer.render_into(&mut undo_ed, &mut undo_frame);
        std::hint::black_box(undo_frame.cells.len());
    });
    bench("redo: render at point after redo (cache)", || {
        let buf = undo_ed.active_buffer_mut();
        buf.point = undo_pos;
        buf.undo.push_boundary();
        buf.insert_at_point("x", false);
        assert!(buf.undo());
        assert!(buf.redo());
        undo_ed.ensure_active_visible();
        undo_renderer.render_into(&mut undo_ed, &mut undo_frame);
        std::hint::black_box(undo_frame.cells.len());
    });

    // Search.
    bench("search: literal isearch SELECT (fresh)", || {
        let mut ed = open_editor(&path, 120, 40);
        ed.active_buffer_mut().point = 0;
        ed.handle_key(KeyStroke::ctrl('s'));
        type_str(&mut ed, "SELECT");
        std::hint::black_box(ed.active_buffer().point);
        ed.handle_key(KeyStroke::ctrl('g'));
    });
    let mut middle_editor = {
        let mut ed = open_editor(&path, 120, 40);
        let pos = find_word_pos(&mut ed, "sqlite3VdbeExec");
        ed.active_buffer_mut().point = pos;
        ed
    };
    bench("search: literal isearch from middle", || {
        middle_editor.handle_key(KeyStroke::ctrl('s'));
        type_str(&mut middle_editor, "sqlite3");
        std::hint::black_box(middle_editor.active_buffer().point);
        middle_editor.handle_key(KeyStroke::ctrl('g'));
    });
    bench("search: regexp isearch", || {
        let mut ed = open_editor(&path, 120, 40);
        ed.active_buffer_mut().point = 0;
        ed.handle_key(KeyStroke::ctrl_meta('s'));
        type_str(&mut ed, "CREATE[^;]{0,80}TABLE");
        std::hint::black_box(ed.active_buffer().point);
        ed.handle_key(KeyStroke::ctrl('g'));
    });
    bench("search: query-replace find", || {
        let mut ed = open_editor(&path, 120, 40);
        ed.active_buffer_mut().point = 0;
        ed.handle_key(KeyStroke::ctrl_meta('%'));
        type_str(&mut ed, "sqlite3VdbeExec\n");
        type_str(&mut ed, "RENAMED\n");
        std::hint::black_box(ed.active_buffer().point);
        ed.handle_key(KeyStroke::ctrl('g'));
    });

    // Completion.
    let mut completion_editor = {
        let mut ed = open_editor(&path, 120, 40);
        let pos = find_word_pos(&mut ed, "sqlite3VdbeExec") + 7;
        ed.active_buffer_mut().point = pos;
        ed
    };
    bench("completion: auto candidates near middle", || {
        let pos = completion_editor.active_buffer().point;
        let ctx = {
            let buf = completion_editor.active_buffer_mut();
            context_at(buf, pos)
        };
        if let Some(ctx) = ctx {
            let cands = candidates_for(&completion_editor, &ctx, false);
            std::hint::black_box(cands.len());
        }
    });
    bench("completion: manual dabbrev all buffers", || {
        let pos = completion_editor.active_buffer().point;
        let ctx = {
            let buf = completion_editor.active_buffer_mut();
            context_at(buf, pos).expect("context")
        };
        let cands = candidates_for(&completion_editor, &ctx, true);
        std::hint::black_box(cands.len());
    });
    bench("minibuffer: flex filter 10000 candidates", || {
        let items: Vec<_> = (0..10_000)
            .map(|i| cemacs::minibuffer::CompletionCandidate::same(format!("src/file_module_{i}.rs")))
            .collect();
        let out = flex_filter("sfmr", items);
        std::hint::black_box(out.len());
    });

    // Rendering (fresh warm syntax cache so this measures rendering only).
    let mut render_ed = open_editor(&path, 120, 40);
    warm_highlight(&mut render_ed);
    render_ed.active_buffer_mut().point = 0;
    render_ed.ensure_active_visible();
    let mut renderer = Renderer::new(120, 40);
    let mut frame = renderer.render(&mut render_ed);
    bench("render: top x200", || {
        for _ in 0..200 {
            renderer.render_into(&mut render_ed, &mut frame);
        }
        std::hint::black_box(frame.cells.len());
    });
    render_ed.active_buffer_mut().point =
        render_ed.active_buffer().text.line_start(lines / 2);
    render_ed.ensure_active_visible();
    bench("render: middle x200", || {
        for _ in 0..200 {
            renderer.render_into(&mut render_ed, &mut frame);
        }
    });
    render_ed.execute_command(CommandId::EndOfBuffer, None);
    bench("render: end x200", || {
        for _ in 0..200 {
            renderer.render_into(&mut render_ed, &mut frame);
        }
    });
    render_ed.execute_command(CommandId::SplitWindowRight, None);
    bench("render: split windows x200", || {
        for _ in 0..200 {
            renderer.render_into(&mut render_ed, &mut frame);
        }
    });
    render_ed.execute_command(CommandId::DeleteOtherWindows, None);

    // Rendering after a middle edit: includes syntax-cache recovery from the
    // nearest checkpoint through the end of the file.
    let warm_pos = find_word_pos(&mut warm, "sqlite3VdbeExec");
    warm.active_buffer_mut().point = warm_pos;
    warm.active_buffer_mut().insert_at_point("x", false);
    warm.execute_command(CommandId::EndOfBuffer, None);
    bench("render: end after edit (cache recovery)", || {
        renderer.render_into(&mut warm, &mut frame);
    });

    // Compilation diagnostics parsing + render.
    bench("compile: parse 5000 diagnostic lines", || {
        let dir = Path::new("/tmp");
        let mut n = 0usize;
        for i in 0..5000 {
            let line = format!("/tmp/sqlite3.c:{i}:5: warning: diagnostic message {i}");
            if cemacs::compile::parse_diagnostic_line(&line, i, dir).is_some() {
                n += 1;
            }
        }
        std::hint::black_box(n);
    });
    bench("compile: start/run simple command", || {
        let mut ed = open_editor(&path, 120, 40);
        start_compilation(&mut ed, "true", Path::new("/tmp"));
        let deadline = Instant::now() + Duration::from_secs(5);
        while ed.compilation_running() && Instant::now() < deadline {
            ed.poll_compilation();
            std::thread::sleep(Duration::from_millis(1));
        }
        std::hint::black_box(ed.compilation.is_some());
    });

    // Dired large directory.
    let dired_dir = env::temp_dir().join(format!("cemacs_bench_dired_{}", std::process::id()));
    let _ = fs::remove_dir_all(&dired_dir);
    fs::create_dir_all(&dired_dir).unwrap();
    for i in 0..2000 {
        fs::write(dired_dir.join(format!("file_{i:04}.txt")), b"x").unwrap();
    }
    bench("dired: open 2000 entries", || {
        let mut ed = Editor::new(120, 40);
        ed.open_directory(&dired_dir).expect("dired");
        std::hint::black_box(ed.active_buffer().text.line_count());
    });
    bench("dired: refresh_if_changed (unchanged)", || {
        let mut ed = Editor::new(120, 40);
        ed.open_directory(&dired_dir).expect("dired");
        for _ in 0..10 {
            std::hint::black_box(ed.active_buffer_mut().dired.as_mut().unwrap().refresh_if_changed().unwrap());
        }
    });
    let _ = fs::remove_dir_all(&dired_dir);

    // Fido path completion.
    let small_dir = env::temp_dir().join(format!("cemacs_bench_fido_{}", std::process::id()));
    let _ = fs::remove_dir_all(&small_dir);
    fs::create_dir_all(&small_dir).unwrap();
    for i in 0..1000 {
        fs::write(small_dir.join(format!("module_{i:04}.rs")), b"").unwrap();
    }
    bench("fido: complete_path_fido 1000 entries", || {
        let out = cemacs::minibuffer::complete_path_fido("mod", &small_dir, false, true);
        std::hint::black_box(out.len());
    });
    let _ = fs::remove_dir_all(&small_dir);

    if let Some(rss) = peak_rss_kb() {
        println!("peak RSS: {rss} kB");
    }
}
