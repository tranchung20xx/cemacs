use std::io::{self, stdout};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use cemacs::display::Renderer;
use cemacs::editor::Editor;
use cemacs::input::TerminalEvent;
use cemacs::keymap::CommandId;
use cemacs::terminal::{AnsiTerminal, Terminal, terminal_size};

fn parse_args() -> (Option<usize>, Vec<PathBuf>) {
    let mut goto_line = None;
    let mut files = Vec::new();
    for arg in std::env::args().skip(1) {
        if let Some(rest) = arg.strip_prefix('+')
            && let Ok(n) = rest.parse::<usize>()
        {
            goto_line = Some(n);
        } else {
            files.push(PathBuf::from(arg));
        }
    }
    (goto_line, files)
}

const POLL_INTERVAL: Duration = Duration::from_millis(500);

fn build_editor(width: u16, height: u16, goto_line: Option<usize>, files: &[PathBuf]) -> Editor {
    let mut editor = Editor::new(width, height);
    editor.clipboard = cemacs::clipboard::Clipboard::default();
    if let Some(history_path) = cemacs::minibuffer::history_file_path() {
        editor.load_history_from(&history_path);
    }

    for path in files {
        if let Err(e) = editor.open_file(path) {
            editor.message(e);
        }
    }
    if let Some(line) = goto_line {
        editor.execute_command(
            CommandId::GotoLine,
            Some(cemacs::editor::PrefixArg::Numeric(line as i64)),
        );
    }
    editor
}

fn run_tui(goto_line: Option<usize>, files: &[PathBuf]) -> io::Result<()> {
    let (w, h) = terminal_size();
    let mut editor = build_editor(w, h, goto_line, &files);

    let mut terminal = AnsiTerminal::new(stdout());
    terminal.enter()?;
    let mut renderer = Renderer::new(w, h);
    let mut frame = renderer.render(&mut editor);
    terminal.present(&frame)?;

    let mut last_activity = Instant::now();
    let mut last_poll = Instant::now();
    while !editor.quit {
        if editor.suspend {
            editor.suspend = false;
            terminal.suspend()?;
            let (nw, nh) = terminal.size();
            editor.resize(nw, nh);
            editor.cursor_visible = true;
            last_activity = Instant::now();
            last_poll = Instant::now();
            terminal.invalidate();
            renderer.render_into(&mut editor, &mut frame);
            terminal.present(&frame)?;
            continue;
        }

        let timeout = if terminal.has_pending() {
            Duration::from_millis(25)
        } else if editor.compilation_running() {
            Duration::from_millis(50)
        } else {
            Duration::from_millis(200)
        };

        let events = match terminal.poll_events(timeout) {
            Ok(events) => events,
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => {
                editor.quit = true;
                break;
            }
            Err(e) => return Err(e),
        };
        let had_events = !events.is_empty();
        let mut changed = false;
        for ev in events {
            editor.cursor_visible = true;
            last_activity = Instant::now();
            match ev {
                TerminalEvent::Key(ks) => {
                    editor.handle_key(ks);
                    changed = true;
                }
                TerminalEvent::Resize(nw, nh) => {
                    editor.resize(nw, nh);
                    changed = true;
                }
            }
        }
        if editor.compilation_running() && editor.poll_compilation() {
            changed = true;
        }
        if last_poll.elapsed() >= POLL_INTERVAL {
            last_poll = Instant::now();
            if editor.poll_dired_auto_revert() {
                changed = true;
            }
            if editor.check_external_change() {
                changed = true;
            }
        }
        if !had_events && last_activity.elapsed() >= Duration::from_millis(500) {
            editor.cursor_visible = !editor.cursor_visible;
            last_activity = Instant::now();
            changed = true;
        }
        if changed {
            renderer.render_into(&mut editor, &mut frame);
            terminal.present(&frame)?;
        }
    }

    terminal.leave()?;
    editor.save_history();
    Ok(())
}

fn main() -> io::Result<()> {
    let (goto_line, files) = parse_args();
    run_tui(goto_line, &files)
}
