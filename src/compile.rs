use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

use crate::ansi::{AnsiParser, AnsiSpan, AnsiStyle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    Error,
    Warning,
    Note,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompilationError {
    pub buf_line: usize,
    pub file: PathBuf,
    pub line: usize,
    pub col: usize,
    pub kind: ErrorKind,
    /// Byte range of the parsed location token within its compilation line.
    pub span: (usize, usize),
    /// Byte range of the file name within the compilation line.
    pub path_span: (usize, usize),
    /// Byte range of the line number within the compilation line.
    pub line_span: (usize, usize),
    /// Byte range of the column number when present.
    pub col_span: Option<(usize, usize)>,
}

fn shift_range(r: (usize, usize), offset: usize) -> (usize, usize) {
    (r.0 + offset, r.1 + offset)
}

fn shifted(mut err: CompilationError, offset: usize) -> CompilationError {
    err.span = shift_range(err.span, offset);
    err.path_span = shift_range(err.path_span, offset);
    err.line_span = shift_range(err.line_span, offset);
    err.col_span = err.col_span.map(|r| shift_range(r, offset));
    err
}

#[derive(Debug)]
pub enum CompilationMsg {
    Line(String),
    Finished(Option<i32>),
    SpawnError(String),
}

pub struct CompilationProcess {
    pub rx: mpsc::Receiver<CompilationMsg>,
    pub child_pid: Arc<AtomicU32>,
}

impl CompilationProcess {
    pub fn kill(&self) {
        let pid = self.child_pid.load(Ordering::SeqCst);
        if pid == 0 {
            return;
        }
        #[cfg(unix)]
        {
            // The child is started in its own process group (process_group(0)).
            if let Some(pid) = rustix::process::Pid::from_raw(pid as i32) {
                let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::TERM);
            }
        }
        #[cfg(windows)]
        {
            let _ = Command::new("taskkill")
                .args(["/PID", &pid.to_string(), "/T", "/F"])
                .status();
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = Command::new("kill").args(["-TERM", &pid.to_string()]).status();
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompilationKind {
    Compile,
    Grep,
    Shell,
    AsyncShell,
}

impl CompilationKind {
    pub fn buffer_name(self) -> &'static str {
        match self {
            CompilationKind::Compile | CompilationKind::Grep => "*compilation*",
            CompilationKind::Shell => "*Shell Command Output*",
            CompilationKind::AsyncShell => "*Async Shell Command*",
        }
    }

    pub fn started_label(self) -> &'static str {
        match self {
            CompilationKind::Compile => "Compilation started",
            CompilationKind::Grep => "Grep started",
            CompilationKind::Shell => "Shell command started",
            CompilationKind::AsyncShell => "Async shell command started",
        }
    }

    pub fn running_label(self) -> &'static str {
        match self {
            CompilationKind::Compile => "Compiling",
            CompilationKind::Grep => "Searching",
            CompilationKind::Shell | CompilationKind::AsyncShell => "Running",
        }
    }

    pub fn parses_diagnostics(self) -> bool {
        matches!(self, CompilationKind::Compile | CompilationKind::Grep)
    }
}

pub struct CompilationState {
    pub command: String,
    pub dir: PathBuf,
    pub kind: CompilationKind,
    pub errors: Vec<CompilationError>,
    pub current_error: Option<usize>,
    pub exit_code: Option<i32>,
    pub running: bool,
    pub proc: Option<CompilationProcess>,
    /// ANSI SGR spans per compilation buffer line (keyed by buffer line).
    pub ansi_lines: HashMap<usize, Vec<AnsiSpan>>,
    /// Active ANSI style carried across output lines.
    pub ansi_state: AnsiStyle,
    /// Stateful ANSI parser carrying styles and incomplete escape sequences
    /// across output lines.
    pub ansi_parser: AnsiParser,
}

impl CompilationState {
    pub fn new(command: String, dir: PathBuf) -> Self {
        Self {
            command,
            dir,
            kind: CompilationKind::Compile,
            errors: Vec::new(),
            current_error: None,
            exit_code: None,
            running: false,
            proc: None,
            ansi_lines: HashMap::new(),
            ansi_state: AnsiStyle::default(),
            ansi_parser: AnsiParser::new(),
        }
    }
}

pub fn shell_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('\'');
    for c in s.chars() {
        if c == '\'' {
            out.push_str("'\\''");
        } else {
            out.push(c);
        }
    }
    out.push('\'');
    out
}

/// Build the default ripgrep command template used by `grep-find`:
/// `rg -uu --no-heading --color=never -nSe '<pattern>'`.
pub fn grep_find_command(pattern: &str) -> String {
    format!(
        "rg -uu --no-heading --color=never -nSe {}",
        shell_quote(pattern)
    )
}

fn shell_command(command: &str) -> Command {
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", command]);
        c
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut c = Command::new("sh");
        c.args(["-c", command]);
        c
    };
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd
}

pub fn spawn_compilation(command: &str, dir: &Path) -> Result<CompilationProcess, String> {
    let mut cmd = shell_command(command);
    // Merge stdout and stderr into one pipe so output reaches the
    // compilation buffer in the same order the process wrote it.
    let (reader, writer) = os_pipe::pipe().map_err(|e| format!("Failed to create pipe: {e}"))?;
    let err_writer = writer
        .try_clone()
        .map_err(|e| format!("Failed to clone pipe: {e}"))?;
    let mut child = cmd
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(writer))
        .stderr(Stdio::from(err_writer))
        .spawn()
        .map_err(|e| format!("Failed to spawn '{command}': {e}"))?;
    // Drop the command so the parent does not hold the pipe write ends open
    // after the child exits.
    drop(cmd);

    let pid = child.id();
    let child_pid = Arc::new(AtomicU32::new(pid));
    let (tx, rx) = mpsc::channel();

    let pid_ref = Arc::clone(&child_pid);
    thread::spawn(move || {
        let mut reader = BufReader::new(reader);
        let mut buf = Vec::new();
        loop {
            buf.clear();
            match reader.read_until(b'\n', &mut buf) {
                Ok(0) => break,
                Ok(_) => {
                    if buf.last() == Some(&b'\n') {
                        buf.pop();
                        if buf.last() == Some(&b'\r') {
                            buf.pop();
                        }
                    }
                    let line = String::from_utf8_lossy(&buf).into_owned();
                    if tx.send(CompilationMsg::Line(line)).is_err() {
                        // The receiver was dropped; stop the child so it
                        // cannot block on a full pipe, then reap it.
                        let _ = child.kill();
                        let _ = child.wait();
                        pid_ref.store(0, Ordering::SeqCst);
                        return;
                    }
                }
                Err(_) => break,
            }
        }
        match child.wait() {
            Ok(status) => {
                pid_ref.store(0, Ordering::SeqCst);
                let _ = tx.send(CompilationMsg::Finished(status.code()));
            }
            Err(e) => {
                pid_ref.store(0, Ordering::SeqCst);
                let _ = tx.send(CompilationMsg::SpawnError(e.to_string()));
            }
        }
    });

    Ok(CompilationProcess { rx, child_pid })
}

pub struct ShellOutput {
    pub text: String,
    pub exit_code: Option<i32>,
}

/// Run a shell command synchronously in `dir`, capturing merged stdout and
/// stderr in write order.
pub fn run_shell_command_sync(command: &str, dir: &Path) -> Result<ShellOutput, String> {
    let mut cmd = shell_command(command);
    let (mut reader, writer) = os_pipe::pipe().map_err(|e| format!("Failed to create pipe: {e}"))?;
    let err_writer = writer
        .try_clone()
        .map_err(|e| format!("Failed to clone pipe: {e}"))?;
    let mut child = cmd
        .current_dir(dir)
        .stdin(Stdio::null())
        .stdout(Stdio::from(writer))
        .stderr(Stdio::from(err_writer))
        .spawn()
        .map_err(|e| format!("Failed to spawn '{command}': {e}"))?;
    drop(cmd);
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|e| format!("Failed to read command output: {e}"))?;
    let status = child
        .wait()
        .map_err(|e| format!("Failed to wait for '{command}': {e}"))?;
    Ok(ShellOutput {
        text: String::from_utf8_lossy(&bytes).into_owned(),
        exit_code: status.code(),
    })
}

/// Parse a compiler diagnostic line.
///
/// Supported formats:
/// - Rustc: `  --> src/main.rs:12:5`
/// - GCC/Clang/generic: `path/to/file.rs:12:5: error: ...` / `warning:` / `note:`
/// - Short: `path/to/file.rs:12: ...`
/// - Python: `  File "script.py", line 17`
///
/// Returned highlight spans are char offsets into `line`.
pub fn parse_diagnostic_line(
    line: &str,
    buf_line: usize,
    base_dir: &Path,
) -> Option<CompilationError> {
    let mut err = parse_diagnostic_line_bytes(line, buf_line, base_dir)?;
    let conv = |(a, b): (usize, usize)| {
        (
            crate::buffer::str_byte_to_char(line, a),
            crate::buffer::str_byte_to_char(line, b),
        )
    };
    err.span = conv(err.span);
    err.path_span = conv(err.path_span);
    err.line_span = conv(err.line_span);
    err.col_span = err.col_span.map(conv);
    Some(err)
}

fn parse_diagnostic_line_bytes(
    line: &str,
    buf_line: usize,
    base_dir: &Path,
) -> Option<CompilationError> {
    let trimmed = line.trim();
    let trim_start = line.len() - line.trim_start().len();

    // Rustc arrow format
    if let Some(rest) = trimmed.strip_prefix("--> ") {
        return parse_colon_location(rest, buf_line, base_dir, ErrorKind::Error)
            .map(|e| shifted(e, trim_start + 4));
    }

    // Python traceback format
    if let Some(rest) = trimmed.strip_prefix("File \"")
        && let Some((file_str, after)) = rest.split_once("\", line ")
    {
        let num_str: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        if let Ok(line_no) = num_str.parse::<usize>()
            && line_no > 0
        {
            let file = resolve_path(base_dir, file_str);
            let line_start = trimmed.len() - after.len();
            let end = line_start + num_str.len();
            let path_start = trimmed.find('"').map(|i| i + 1).unwrap_or(0);
            return Some(shifted(
                CompilationError {
                    buf_line,
                    file,
                    line: line_no,
                    col: 1,
                    kind: ErrorKind::Error,
                    span: (0, end),
                    path_span: (path_start, path_start + file_str.len()),
                    line_span: (line_start, end),
                    col_span: None,
                },
                trim_start,
            ));
        }
    }

    // Generic `file:line[:col]: [error|warning|note:] ...`
    let kind = if trimmed.contains(": error")
        || trimmed.contains(": fatal error")
        || trimmed.starts_with("error[")
        || trimmed.starts_with("error:")
    {
        ErrorKind::Error
    } else if trimmed.contains(": warning") || trimmed.contains(": fatal warning") {
        ErrorKind::Warning
    } else if trimmed.contains(": note") {
        ErrorKind::Note
    } else {
        // Require either a column or known extension to avoid false positives.
        ErrorKind::Error
    };

    if let Some(err) = parse_parenthesized_location(trimmed, buf_line, base_dir, kind) {
        return Some(shifted(err, trim_start));
    }
    if let Some(err) = parse_shell_location(trimmed, buf_line, base_dir, kind) {
        return Some(shifted(err, trim_start));
    }
    if let Some(err) = parse_colon_location(trimmed, buf_line, base_dir, kind) {
        let has_severity = trimmed.contains(": error")
            || trimmed.contains(": fatal error")
            || trimmed.contains(": warning")
            || trimmed.contains(": note");
        let has_ext = err.file.extension().is_some();
        let exists_on_disk = err.file.exists();
        let path_like = file_part_is_path_like(trimmed);
        if has_severity || has_ext || exists_on_disk || path_like {
            return Some(shifted(err, trim_start));
        }
    }

    // Fallback for wrapper/stack/panic lines containing an embedded
    // `file:line[:col]` token, e.g.:
    //   thread 'main' panicked at src/main.rs:5:5:
    //   at pkg.Class.fn(File.java:12)
    //   at fn (src/app.ts:10:5)
    //   CMake Error at CMakeLists.txt:12 (message):
    parse_embedded_location(trimmed, buf_line, base_dir, kind).map(|e| shifted(e, trim_start))
}

fn parse_parenthesized_location(
    s: &str,
    buf_line: usize,
    base_dir: &Path,
    kind: ErrorKind,
) -> Option<CompilationError> {
    let open = s.find('(')?;
    let close = open + 1 + s[open + 1..].find(')')?;
    let file = s[..open].trim().trim_matches('"');
    if file.is_empty() || file.chars().any(char::is_whitespace) {
        return None;
    }
    let raw_inside = &s[open + 1..close];
    let inside = raw_inside.trim();
    let inside_offset = open + 1 + (raw_inside.len() - raw_inside.trim_start().len());
    let (line_part, col_part) = if let Some((l, c)) = inside.split_once(',') {
        (l, Some(c))
    } else if let Some((l, c)) = inside.split_once(':') {
        (l, Some(c))
    } else {
        (inside, None)
    };
    let line_text = line_part.trim();
    let line_no = line_text.parse::<usize>().ok()?;
    if line_no == 0 {
        return None;
    }
    let line_start = inside_offset + inside.find(line_text).unwrap_or(0);
    let col_no = col_part
        .and_then(|c| c.trim().parse::<usize>().ok())
        .filter(|&c| c > 0)
        .unwrap_or(1);
    let col_span = col_part.and_then(|c| {
        let ct = c.trim();
        if ct.is_empty() {
            return None;
        }
        let pos = inside.rfind(ct)?;
        let start = inside_offset + pos;
        Some((start, start + ct.len()))
    });
    Some(CompilationError {
        buf_line,
        file: resolve_path(base_dir, file),
        line: line_no,
        col: col_no,
        kind,
        span: (0, close + 1),
        path_span: (0, open),
        line_span: (line_start, line_start + line_text.len()),
        col_span,
    })
}

fn parse_shell_location(
    s: &str,
    buf_line: usize,
    base_dir: &Path,
    kind: ErrorKind,
) -> Option<CompilationError> {
    let marker = ": line ";
    let pos = s.find(marker)?;
    let file = s[..pos].trim().trim_matches('"');
    if file.is_empty() || file.chars().any(char::is_whitespace) {
        return None;
    }
    let rest = &s[pos + marker.len()..];
    let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 {
        return None;
    }
    let line_no = rest[..digits].parse::<usize>().ok()?;
    if line_no == 0 || !rest[digits..].starts_with(':') {
        return None;
    }
    let pathlike = file.contains('/')
        || file.contains('\\')
        || Path::new(file).extension().is_some()
        || resolve_path(base_dir, file).exists();
    if !pathlike {
        return None;
    }
    if let Some(name) = Path::new(file).file_name().and_then(|n| n.to_str())
        && matches!(name, "sh" | "bash" | "dash" | "zsh" | "ksh")
    {
        return None;
    }
    let line_start = pos + marker.len();
    Some(CompilationError {
        buf_line,
        file: resolve_path(base_dir, file),
        line: line_no,
        col: 1,
        kind,
        span: (0, line_start + digits),
        path_span: (0, pos),
        line_span: (line_start, line_start + digits),
        col_span: None,
    })
}

fn parse_embedded_location(
    s: &str,
    buf_line: usize,
    base_dir: &Path,
    kind: ErrorKind,
) -> Option<CompilationError> {
    let bytes = s.as_bytes();
    for (pos, b) in bytes.iter().enumerate() {
        if *b != b':' {
            continue;
        }
        let after = &s[pos + 1..];
        let digits = after.bytes().take_while(u8::is_ascii_digit).count();
        if digits == 0 {
            continue;
        }
        let before = &s[..pos];
        let start = before
            .char_indices()
            .rev()
            .find(|(_, c)| {
                c.is_whitespace()
                    || matches!(c, '(' | ')' | '[' | ']' | ',' | '\'' | '"' | '<' | '>')
            })
            .map(|(i, c)| i + c.len_utf8())
            .unwrap_or(0);
        let raw_before = &before[start..];
        let file = raw_before.trim();
        let path_start = start + (raw_before.len() - raw_before.trim_start().len());
        if file.is_empty() || file.contains("://") {
            continue;
        }
        let pathlike = file.contains('/')
            || file.contains('\\')
            || Path::new(file).extension().is_some()
            || resolve_path(base_dir, file).exists();
        if !pathlike {
            continue;
        }
        let Ok(line_no) = after[..digits].parse::<usize>() else {
            continue;
        };
        if line_no == 0 {
            continue;
        }
        let line_start = pos + 1;
        let line_end = line_start + digits;
        let mut col_no = 1usize;
        let mut end = line_end;
        let mut col_span = None;
        if let Some(rest) = after[digits..].strip_prefix(':') {
            let col_digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if col_digits > 0
                && let Ok(c) = rest[..col_digits].parse::<usize>()
                && c > 0
            {
                col_no = c;
                let col_start = line_end + 1;
                end = col_start + col_digits;
                col_span = Some((col_start, end));
            }
        }
        return Some(CompilationError {
            buf_line,
            file: resolve_path(base_dir, file),
            line: line_no,
            col: col_no,
            kind,
            span: (start, end),
            path_span: (path_start, path_start + file.len()),
            line_span: (line_start, line_end),
            col_span,
        });
    }
    None
}

/// Split `file:line[:col][: rest]` into `(file, after_colon)`. Handles quoted
/// paths (which may contain spaces) and Windows drive-letter prefixes.
fn split_location_parts(s: &str) -> Option<(&str, &str)> {
    if let Some(rest) = s.strip_prefix('"') {
        let end = rest.find('"')?;
        let file = &rest[..end];
        let after = rest[end + 1..].strip_prefix(':')?;
        if file.is_empty() {
            return None;
        }
        return Some((file, after));
    }
    let bytes = s.as_bytes();
    let mut from = 0usize;
    loop {
        let rel = s[from..].find(':')?;
        let pos = from + rel;
        from = pos + 1;
        // Skip a Windows drive prefix such as `C:\` / `C:/`.
        if pos == 1
            && bytes.first().is_some_and(u8::is_ascii_alphabetic)
            && bytes
                .get(2)
                .is_some_and(|b| *b == b'\\' || *b == b'/')
        {
            continue;
        }
        let file = &s[..pos];
        if file.is_empty() {
            return None;
        }
        if file.contains(' ') {
            return None;
        }
        let after = &s[pos + 1..];
        if after.starts_with(|c: char| c.is_ascii_digit()) {
            return Some((file, after));
        }
    }
}

fn parse_colon_location(
    s: &str,
    buf_line: usize,
    base_dir: &Path,
    kind: ErrorKind,
) -> Option<CompilationError> {
    let trimmed = s.trim();
    let base = s.len() - s.trim_start().len();
    let (file_part, after) = split_location_parts(trimmed)?;
    let mut parts = after.splitn(3, ':');
    let line_part = parts.next()?;
    let line_no = line_part.trim().parse::<usize>().ok()?;
    if line_no == 0 {
        return None;
    }
    let mut consumed = line_part.trim_end().len();
    let col_part = parts.next();
    let parsed_col = col_part
        .and_then(|c| c.trim().parse::<usize>().ok())
        .filter(|&c| c > 0);
    let col_no = parsed_col.unwrap_or(1);
    if parsed_col.is_some()
        && let Some(c) = col_part
    {
        consumed += 1 + c.trim_end().len();
    }
    let start = base;
    let after_start = trimmed.len() - after.len();
    let end = base + after_start + consumed;
    let path_end = after_start.saturating_sub(1);
    let line_text = line_part.trim();
    let line_lead = line_part.len() - line_part.trim_start().len();
    let line_start = after_start + line_lead;
    let col_span = if parsed_col.is_some()
        && let Some(c) = col_part
    {
        let ctext = c.trim();
        if ctext.is_empty() {
            None
        } else {
            let clead = c.len() - c.trim_start().len();
            let cs = after_start + line_part.len() + 1 + clead;
            Some((base + cs, base + cs + ctext.len()))
        }
    } else {
        None
    };

    Some(CompilationError {
        buf_line,
        file: resolve_path(base_dir, file_part.trim()),
        line: line_no,
        col: col_no,
        kind,
        span: (start, end),
        path_span: (base, base + path_end),
        line_span: (base + line_start, base + line_start + line_text.len()),
        col_span,
    })
}

fn is_windows_absolute(raw: &str) -> bool {
    let b = raw.as_bytes();
    b.len() >= 3
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
        && (b[2] == b'\\' || b[2] == b'/')
}

fn resolve_path(base_dir: &Path, raw: &str) -> PathBuf {
    let p = Path::new(raw);
    if p.is_absolute() || is_windows_absolute(raw) {
        p.to_path_buf()
    } else {
        base_dir.join(p)
    }
}

/// First `file:` field looks like a path even if it has no extension
/// (e.g. `Makefile:3:...`, `src/main.rs:12:...`, `/abs/path:1:...`).
fn file_part_is_path_like(s: &str) -> bool {
    let Some((file_part, _)) = split_location_parts(s.trim()) else {
        return false;
    };
    if file_part.contains('/') || file_part.contains('\\') {
        return true;
    }
    Path::new(file_part).extension().is_some()
}