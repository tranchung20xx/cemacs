use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Url(String),
    Local {
        raw: String,
        line: Option<usize>,
        col: Option<usize>,
    },
}

const URL_SCHEMES: &[&str] = &["http://", "https://", "ftp://", "mailto:"];

fn is_delimiter(c: char) -> bool {
    c.is_whitespace()
        || matches!(
            c,
            '(' | ')' | '[' | ']' | '{' | '}' | '<' | '>' | '"' | '\'' | '`'
        )
}

use crate::buffer::str_char_to_byte;

fn trim_trailing_punctuation(s: &str) -> &str {
    s.trim_end_matches(|c: char| matches!(c, '.' | ',' | ';' | ':' | '!' | '?'))
}

/// Character index pair `(start, end)` of a double-quoted segment containing
/// `point`, including an optional `:line[:col]` suffix after the closing quote.
fn quoted_token(line: &str, point: usize) -> Option<String> {
    let before = &line[..point];
    let open = before.rfind('"')?;
    if before[open + 1..].contains('"') {
        return None;
    }
    let close_rel = line[point..].find('"')?;
    let close = point + close_rel;
    let inner = &line[open + 1..close];
    if inner.is_empty() {
        return None;
    }
    let rest = &line[close + 1..];
    let suffix_len = rest
        .char_indices()
        .take_while(|(_, c)| !c.is_whitespace() && !matches!(c, ',' | ';'))
        .last()
        .map(|(i, c)| i + c.len_utf8())
        .unwrap_or(0);
    let suffix = &rest[..suffix_len];
    let token = format!("{inner}{suffix}");
    let trimmed = trim_trailing_punctuation(&token);
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn plain_token(line: &str, point: usize) -> Option<String> {
    let mut start = point;
    for (i, c) in line[..point].char_indices().rev() {
        if is_delimiter(c) {
            break;
        }
        start = i;
    }
    let mut end = point;
    for (i, c) in line[point..].char_indices() {
        if is_delimiter(c) {
            break;
        }
        end = point + i + c.len_utf8();
    }
    let token = trim_trailing_punctuation(&line[start..end]);
    if token.is_empty() {
        None
    } else {
        Some(token.to_string())
    }
}

/// Extract the token around `point` (a char offset within `line`).
pub fn token_at(line: &str, point: usize) -> Option<String> {
    let point = str_char_to_byte(line, point);
    quoted_token(line, point).or_else(|| plain_token(line, point))
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            )
        {
            out.push((hi * 16 + lo) as u8);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn split_location(token: &str) -> (String, Option<usize>, Option<usize>) {
    let mut file = token.to_string();
    let mut line_no = None;
    let mut col_no = None;

    if let Some(pos) = file.rfind(':')
        && pos > 0
        && file[pos + 1..].chars().all(|c| c.is_ascii_digit())
        && !file[pos + 1..].is_empty()
    {
        let n1 = file[pos + 1..].parse::<usize>().unwrap_or(0);
        let before = &file[..pos];
        if n1 > 0 {
            if let Some(pos2) = before.rfind(':')
                && pos2 > 0
                && !before[pos2 + 1..].is_empty()
                && before[pos2 + 1..].chars().all(|c| c.is_ascii_digit())
            {
                let n2 = before[pos2 + 1..].parse::<usize>().unwrap_or(0);
                if n2 > 0 {
                    line_no = Some(n2);
                    col_no = Some(n1);
                    file.truncate(pos2);
                }
            }
            if line_no.is_none() {
                line_no = Some(n1);
                file.truncate(pos);
            }
        }
    }
    (file, line_no, col_no)
}

fn parse_file_url(token: &str) -> Option<Target> {
    let rest = &token[7..];
    let rest = rest.strip_prefix("localhost").unwrap_or(rest);
    if rest.is_empty() {
        return None;
    }
    let raw = percent_decode(rest);
    Some(Target::Local {
        raw,
        line: None,
        col: None,
    })
}

/// Classify a token as a URL or a local file reference.
pub fn parse_target(token: &str) -> Option<Target> {
    let lower = token.to_ascii_lowercase();
    if lower.starts_with("file://") {
        return parse_file_url(token);
    }
    if URL_SCHEMES.iter().any(|scheme| lower.starts_with(scheme)) {
        return Some(Target::Url(token.to_string()));
    }
    let (raw, line, col) = split_location(token);
    if raw.is_empty() {
        return None;
    }
    Some(Target::Local { raw, line, col })
}

/// Extract and classify the target at `point` within `line`.
pub fn target_at(line: &str, point: usize) -> Option<Target> {
    parse_target(&token_at(line, point)?)
}

/// Resolve a local ffap path against `base_dir`, expanding `~`.
pub fn resolve_local(raw: &str, base_dir: &Path) -> PathBuf {
    let expanded = crate::minibuffer::expand_tilde(raw);
    crate::minibuffer::resolve_against(base_dir, &expanded)
}

/// Launch a URL with the platform's default opener without using a shell.
pub fn open_url(url: &str) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    let mut cmd = {
        let mut c = Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(windows)]
    let mut cmd = {
        let mut c = Command::new("cmd");
        c.args(["/C", "start", ""]).arg(url);
        c
    };
    #[cfg(not(any(target_os = "macos", windows)))]
    let mut cmd = {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    cmd.spawn()
        .map(|_| ())
        .map_err(|e| format!("Cannot open URL: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_and_local_target_parsing() {
        let line = "error at src/main.rs:12:5: bad";
        assert_eq!(
            target_at(line, line.find("main").unwrap()),
            Some(Target::Local {
                raw: "src/main.rs".into(),
                line: Some(12),
                col: Some(5)
            })
        );
        let quoted = "see \"/tmp/my file.txt\":7, please";
        assert_eq!(
            target_at(quoted, quoted.find("my").unwrap()),
            Some(Target::Local {
                raw: "/tmp/my file.txt".into(),
                line: Some(7),
                col: None
            })
        );
    }

    #[test]
    fn url_and_file_url_parsing() {
        let line = "visit https://example.com/a?b=1.";
        assert_eq!(
            target_at(line, 10),
            Some(Target::Url("https://example.com/a?b=1".into()))
        );
        let file = "file:///tmp/a%20b.rs";
        assert_eq!(
            target_at(file, 8),
            Some(Target::Local {
                raw: "/tmp/a b.rs".into(),
                line: None,
                col: None
            })
        );
    }
}