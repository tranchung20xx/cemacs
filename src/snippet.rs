use std::fs;
use std::io;
use std::path::Path;

use crate::buffer::Buffer;
use crate::modes::ModeId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snippet {
    pub trigger: String,
    pub body: String,
}

/// Snippet definitions: small built-in set scoped by major mode plus global
/// user snippets loaded from `~/.config/cemacs/snippets`.
#[derive(Debug, Clone, Default)]
pub struct SnippetBook {
    builtins: Vec<(ModeId, Snippet)>,
    user: Vec<Snippet>,
}

impl SnippetBook {
    pub fn builtin() -> Self {
        let mut book = Self::default();
        let mut add = |mode: ModeId, trigger: &str, body: &str| {
            book.builtins.push((
                mode,
                Snippet {
                    trigger: trigger.to_string(),
                    body: body.to_string(),
                },
            ));
        };

        add(
            ModeId::Rust,
            "fn",
            "fn main() {\n    \n}",
        );
        add(
            ModeId::Rust,
            "for",
            "for item in iter {\n    \n}",
        );
        add(
            ModeId::Rust,
            "match",
            "match value {\n    _ => {}\n}",
        );
        add(
            ModeId::Rust,
            "test",
            "#[test]\nfn test_name() {\n    \n}",
        );

        add(
            ModeId::C,
            "for",
            "for (int i = 0; i < n; i++) {\n    \n}",
        );
        add(
            ModeId::C,
            "main",
            "int main(int argc, char **argv) {\n    \n}",
        );
        add(
            ModeId::Cpp,
            "for",
            "for (int i = 0; i < n; i++) {\n    \n}",
        );
        add(
            ModeId::Cpp,
            "main",
            "int main(int argc, char **argv) {\n    \n}",
        );

        add(
            ModeId::Go,
            "func",
            "func name() {\n    \n}",
        );
        add(
            ModeId::Go,
            "for",
            "for i := 0; i < n; i++ {\n    \n}",
        );

        add(
            ModeId::Java,
            "class",
            "public class Name {\n    \n}",
        );
        add(
            ModeId::Java,
            "main",
            "public static void main(String[] args) {\n    \n}",
        );
        add(
            ModeId::Java,
            "for",
            "for (int i = 0; i < n; i++) {\n    \n}",
        );

        add(
            ModeId::Python,
            "def",
            "def name():\n    ",
        );
        add(
            ModeId::Python,
            "for",
            "for item in items:\n    ",
        );

        book
    }

    /// Replace the user snippet list from a file. Missing files yield an
    /// empty user list; malformed lines are ignored.
    pub fn load_user_from(&mut self, path: &Path) -> io::Result<()> {
        let text = match fs::read_to_string(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        self.user = parse_snippets(&text);
        Ok(())
    }

    pub fn user_snippets(&self) -> &[Snippet] {
        &self.user
    }

    /// Snippets available for `mode`: mode built-ins first, then user
    /// snippets (which override built-ins with the same trigger).
    pub fn available(&self, mode: ModeId) -> Vec<Snippet> {
        let mut out: Vec<Snippet> = Vec::new();
        for (m, s) in &self.builtins {
            if *m == mode {
                upsert(&mut out, s.clone());
            }
        }
        for s in &self.user {
            upsert(&mut out, s.clone());
        }
        out
    }

    pub fn find(&self, mode: ModeId, trigger: &str) -> Option<&Snippet> {
        if let Some(s) = self.user.iter().find(|s| s.trigger == trigger) {
            return Some(s);
        }
        self.builtins
            .iter()
            .find(|(m, s)| *m == mode && s.trigger == trigger)
            .map(|(_, s)| s)
    }
}

fn upsert(out: &mut Vec<Snippet>, snippet: Snippet) {
    if let Some(existing) = out.iter_mut().find(|s| s.trigger == snippet.trigger) {
        *existing = snippet;
    } else {
        out.push(snippet);
    }
}

/// Parse `trigger<TAB>body` lines. `#` comments and blank lines are ignored;
/// bodies support `\n`, `\t`, and `\\` escapes.
pub fn parse_snippets(text: &str) -> Vec<Snippet> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let Some((trigger, raw_body)) = line.split_once('\t') else {
            continue;
        };
        let trigger = trigger.trim();
        if trigger.is_empty() {
            continue;
        }
        let body = unescape_body(raw_body);
        if body.is_empty() {
            continue;
        }
        out.push(Snippet {
            trigger: trigger.to_string(),
            body,
        });
    }
    out
}

fn unescape_body(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

/// Word token immediately before point in the current line, using the same
/// identifier-ish characters accepted for snippet triggers.
pub fn trigger_before_point(buf: &Buffer) -> Option<(usize, String)> {
    let point = buf.point.min(buf.text.len_chars());
    let line = buf.text.pos_to_line(point);
    let line_start = buf.text.line_start(line);
    let mut start = point;
    while start > line_start {
        let prev = start.saturating_sub(1);
        match buf.text.char_at(prev) {
            Some(c) if c.is_alphanumeric() || matches!(c, '_' | '-') => start = prev,
            _ => break,
        }
    }
    if start == point {
        None
    } else {
        Some((start, buf.text.slice(start, point)))
    }
}

fn line_indent(buf: &Buffer, pos: usize) -> String {
    let line = buf.text.pos_to_line(pos.min(buf.text.len_chars()));
    let line_start = buf.text.line_start(line);
    let mut end = line_start;
    let line_end = buf.text.line_range(line).1;
    while end < line_end {
        match buf.text.char_at(end) {
            Some(' ' | '\t') => end = (end + 1).min(buf.text.len_chars()),
            _ => break,
        }
    }
    buf.text.slice(line_start, end)
}

fn indent_body(body: &str, indent: &str) -> String {
    if indent.is_empty() || !body.contains('\n') {
        return body.to_string();
    }
    let mut out = String::with_capacity(body.len() + indent.len() * body.matches('\n').count());
    for (i, part) in body.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
            out.push_str(indent);
        }
        out.push_str(part);
    }
    out
}

/// Replace the trigger token before point with a matching snippet body.
pub fn expand_trigger(buf: &mut Buffer, mode: ModeId, snippets: &SnippetBook) -> bool {
    if buf.read_only {
        return false;
    }
    let Some((start, trigger)) = trigger_before_point(buf) else {
        return false;
    };
    let Some(snippet) = snippets.find(mode, &trigger) else {
        return false;
    };
    let body = snippet.body.clone();
    let indent = line_indent(buf, start);
    let formatted = indent_body(&body, &indent);
    let end = buf.point;
    buf.undo.break_undo_chain();
    buf.undo.push_boundary();
    buf.delete(start, end);
    buf.insert(start, &formatted, false);
    buf.point = start + formatted.chars().count();
    true
}

/// Insert a snippet body at point, indenting continuation lines to the
/// current line's indentation. Returns true if inserted.
pub fn insert_body(buf: &mut Buffer, body: &str) -> bool {
    if buf.read_only || body.is_empty() {
        return false;
    }
    let indent = line_indent(buf, buf.point);
    let formatted = indent_body(body, &indent);
    let at = buf.point;
    buf.undo.break_undo_chain();
    buf.undo.push_boundary();
    buf.insert(at, &formatted, false);
    buf.point = at + formatted.chars().count();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_handles_comments_escapes_and_bad_lines() {
        let parsed = parse_snippets(
            "# comment\n\nfn\tfn main() {\\n    \\n}\\n\\t\\\\\nbadline\n\tempty\ntr\t\n",
        );
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].trigger, "fn");
        assert_eq!(parsed[0].body, "fn main() {\n    \n}\n\t\\");
    }
}
