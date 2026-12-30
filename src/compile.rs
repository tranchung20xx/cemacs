use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;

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
}

fn shifted(mut err: CompilationError, offset: usize) -> CompilationError {
    err.span = (err.span.0 + offset, err.span.1 + offset);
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
        unsafe {
            // The child is started in its own process group (process_group(0)).
            libc::kill(-(pid as i32), libc::SIGTERM);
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

pub struct CompilationState {
    pub command: String,
    pub dir: PathBuf,
    pub errors: Vec<CompilationError>,
    pub current_error: Option<usize>,
    pub exit_code: Option<i32>,
    pub running: bool,
    pub proc: Option<CompilationProcess>,
}

impl CompilationState {
    pub fn new(command: String, dir: PathBuf) -> Self {
        Self {
            command,
            dir,
            errors: Vec::new(),
            current_error: None,
            exit_code: None,
            running: false,
            proc: None,
        }
    }
}

pub fn spawn_compilation(command: &str, dir: &Path) -> Result<CompilationProcess, String> {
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
    let mut child = cmd
        .current_dir(dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("Failed to spawn '{command}': {e}"))?;

    let pid = child.id();
    let child_pid = Arc::new(AtomicU32::new(pid));
    let (tx, rx) = mpsc::channel();

    let stdout = child.stdout.take();
    let stderr = child.stderr.take();

    let tx_out = tx.clone();
    let h_out = stdout.map(|out| {
        thread::spawn(move || {
            let reader = BufReader::new(out);
            for line in reader.lines().map_while(Result::ok) {
                if tx_out.send(CompilationMsg::Line(line)).is_err() {
                    break;
                }
            }
        })
    });

    let tx_err = tx.clone();
    let h_err = stderr.map(|err| {
        thread::spawn(move || {
            let reader = BufReader::new(err);
            for line in reader.lines().map_while(Result::ok) {
                if tx_err.send(CompilationMsg::Line(line)).is_err() {
                    break;
                }
            }
        })
    });

    let pid_ref = Arc::clone(&child_pid);
    thread::spawn(move || {
        if let Some(h) = h_out {
            let _ = h.join();
        }
        if let Some(h) = h_err {
            let _ = h.join();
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

/// Parse common compiler diagnostic formats:
/// - Rustc: `  --> src/main.rs:12:5`
/// - GCC/Clang/generic: `path/to/file.rs:12:5: error: ...` / `warning:` / `note:`
/// - Short: `path/to/file.rs:12: ...`
/// - Python: `  File "script.py", line 17`
pub fn parse_diagnostic_line(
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
            let end = trimmed.len() - after.len() + num_str.len();
            return Some(shifted(
                CompilationError {
                    buf_line,
                    file,
                    line: line_no,
                    col: 1,
                    kind: ErrorKind::Error,
                    span: (0, end),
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
    let inside = s[open + 1..close].trim();
    let (line_part, col_part) = if let Some((l, c)) = inside.split_once(',') {
        (l, Some(c))
    } else if let Some((l, c)) = inside.split_once(':') {
        (l, Some(c))
    } else {
        (inside, None)
    };
    let line_no = line_part.trim().parse::<usize>().ok()?;
    if line_no == 0 {
        return None;
    }
    let col_no = col_part
        .and_then(|c| c.trim().parse::<usize>().ok())
        .filter(|&c| c > 0)
        .unwrap_or(1);
    Some(CompilationError {
        buf_line,
        file: resolve_path(base_dir, file),
        line: line_no,
        col: col_no,
        kind,
        span: (0, close + 1),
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
    Some(CompilationError {
        buf_line,
        file: resolve_path(base_dir, file),
        line: line_no,
        col: 1,
        kind,
        span: (0, pos + marker.len() + digits),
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
        let file = before[start..].trim();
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
        let mut col_no = 1usize;
        let mut end = pos + 1 + digits;
        if let Some(rest) = after[digits..].strip_prefix(':') {
            let col_digits = rest.bytes().take_while(u8::is_ascii_digit).count();
            if col_digits > 0
                && let Ok(c) = rest[..col_digits].parse::<usize>()
                && c > 0
            {
                col_no = c;
                end += 1 + col_digits;
            }
        }
        return Some(CompilationError {
            buf_line,
            file: resolve_path(base_dir, file),
            line: line_no,
            col: col_no,
            kind,
            span: (start, end),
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
    let end = base + (trimmed.len() - after.len()) + consumed;

    Some(CompilationError {
        buf_line,
        file: resolve_path(base_dir, file_part.trim()),
        line: line_no,
        col: col_no,
        kind,
        span: (start, end),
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