use std::path::Path;

pub use crate::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ModeId {
    #[default]
    Fundamental,
    Text,
    Rust,
    C,
    Go,
    Java,
    Python,
    Markdown,
    Json,
    Toml,
    Help,
    BufferList,
    Dired,
    Wdired,
    Compilation,
}

impl ModeId {
    pub fn name(self) -> &'static str {
        match self {
            ModeId::Fundamental => "Fundamental",
            ModeId::Text => "Text",
            ModeId::Rust => "Rust",
            ModeId::C => "C",
            ModeId::Go => "Go",
            ModeId::Java => "Java",
            ModeId::Python => "Python",
            ModeId::Markdown => "Markdown",
            ModeId::Json => "JSON",
            ModeId::Toml => "TOML",
            ModeId::Help => "Help",
            ModeId::BufferList => "Buffer Menu",
            ModeId::Dired => "Dired",
            ModeId::Wdired => "WDired",
            ModeId::Compilation => "Compilation",
        }
    }

    pub fn doc(self) -> &'static str {
        match self {
            ModeId::Fundamental => "Basic major mode with no special syntax highlighting.",
            ModeId::Text => "Major mode for editing plain text.",
            ModeId::Rust => "Major mode for editing Rust source code.",
            ModeId::C => "Major mode for editing C/C++ source code.",
            ModeId::Go => "Major mode for editing Go source code.",
            ModeId::Java => "Major mode for editing Java source code.",
            ModeId::Python => "Major mode for editing Python source code.",
            ModeId::Markdown => "Major mode for editing Markdown documents.",
            ModeId::Json => "Major mode for editing JSON files.",
            ModeId::Toml => "Major mode for editing TOML files.",
            ModeId::Help => "Read-only major mode for viewing help buffers.",
            ModeId::BufferList => "Buffer listing mode (press RET to switch, k to kill, q to quit).",
            ModeId::Dired => "Directory editor (RET/f open, m mark, d flag, x delete, R rename, C copy, + mkdir, C-x C-q wdired).",
            ModeId::Wdired => "Writable Dired (edit filenames/perms/symlinks, C-x C-s / C-c C-c to commit, C-c C-k / C-c ESC to abort).",
            ModeId::Compilation => "Compilation output (RET jump to error, n/p next/prev error, g recompile, k kill, q quit).",
        }
    }

    pub fn comment_prefix(self) -> Option<&'static str> {
        match self {
            ModeId::Rust | ModeId::C | ModeId::Go | ModeId::Java => Some("//"),
            ModeId::Python | ModeId::Toml => Some("#"),
            _ => None,
        }
    }

    pub fn auto_indents_on_ret(self) -> bool {
        matches!(
            self,
            ModeId::Rust
                | ModeId::C
                | ModeId::Go
                | ModeId::Java
                | ModeId::Python
                | ModeId::Json
                | ModeId::Toml
        )
    }

    pub fn keywords(self) -> &'static [&'static str] {
        match self {
            ModeId::Rust => RUST_KEYWORDS,
            ModeId::C => C_KEYWORDS,
            ModeId::Go => GO_KEYWORDS,
            ModeId::Java => JAVA_KEYWORDS,
            ModeId::Python => PYTHON_KEYWORDS,
            ModeId::Json => JSON_KEYWORDS,
            _ => &[],
        }
    }
}

pub fn detect_mode(path: Option<&Path>, content: &str) -> ModeId {
    if let Some(p) = path {
        if let Some(name) = p.file_name().and_then(|s| s.to_str()) {
            match name {
                "Cargo.toml" | "pyproject.toml" => return ModeId::Toml,
                "Makefile" | "makefile" => return ModeId::Fundamental,
                _ => {}
            }
        }
        if let Some(ext) = p.extension().and_then(|s| s.to_str()) {
            match ext.to_ascii_lowercase().as_str() {
                "rs" => return ModeId::Rust,
                "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "hh" => return ModeId::C,
                "go" => return ModeId::Go,
                "java" => return ModeId::Java,
                "py" | "pyi" => return ModeId::Python,
                "md" | "markdown" => return ModeId::Markdown,
                "json" => return ModeId::Json,
                "toml" => return ModeId::Toml,
                "txt" | "org" | "rst" => return ModeId::Text,
                _ => {}
            }
        }
    }
    if let Some(first) = content.lines().next()
        && first.starts_with("#!")
        && first.contains("python")
    {
        return ModeId::Python;
    }
    ModeId::Fundamental
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenKind {
    Default,
    Comment,
    Keyword,
    String,
    Number,
    Type,
    Heading,
    Preprocessor,
    Directory,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize, // byte offset inside the line
    pub end: usize,
    pub kind: TokenKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LexState {
    pub in_block_comment: bool,
    pub in_raw_string: bool,
}

const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "dyn", "else", "enum",
    "extern", "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move",
    "mut", "pub", "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true",
    "type", "unsafe", "use", "where", "while",
];

const C_KEYWORDS: &[&str] = &[
    "auto", "break", "case", "char", "const", "continue", "default", "do", "double", "else",
    "enum", "extern", "float", "for", "goto", "if", "inline", "int", "long", "register",
    "restrict", "return", "short", "signed", "sizeof", "static", "struct", "switch", "typedef",
    "union", "unsigned", "void", "volatile", "while", "class", "namespace", "template", "typename",
    "public", "private", "protected", "virtual", "override", "nullptr", "true", "false", "new",
    "delete",
];

const JAVA_KEYWORDS: &[&str] = &[
    "abstract", "assert", "boolean", "break", "byte", "case", "catch", "char", "class",
    "const", "continue", "default", "do", "double", "else", "enum", "extends", "final",
    "finally", "float", "for", "goto", "if", "implements", "import", "instanceof", "int",
    "interface", "long", "native", "new", "package", "permits", "private", "protected",
    "public", "record", "return", "sealed", "short", "static", "strictfp", "super", "switch",
    "synchronized", "this", "throw", "throws", "transient", "try", "var", "void", "volatile",
    "when", "while", "yield", "true", "false", "null",
];

const PYTHON_KEYWORDS: &[&str] = &[
    "False", "None", "True", "and", "as", "assert", "async", "await", "break", "class", "continue",
    "def", "del", "elif", "else", "except", "finally", "for", "from", "global", "if", "import",
    "in", "is", "lambda", "nonlocal", "not", "or", "pass", "raise", "return", "try", "while",
    "with", "yield",
];

const GO_KEYWORDS: &[&str] = &[
    "break", "default", "func", "interface", "select", "case", "defer", "go", "map",
    "struct", "chan", "else", "goto", "package", "switch", "const", "fallthrough", "if",
    "range", "type", "continue", "for", "import", "return", "var", "true", "false", "iota",
    "nil", "bool", "byte", "complex64", "complex128", "error", "float32", "float64", "int",
    "int8", "int16", "int32", "int64", "rune", "string", "uint", "uint8", "uint16", "uint32",
    "uint64", "uintptr",
];

const JSON_KEYWORDS: &[&str] = &["true", "false", "null"];

pub fn highlight_line(mode: ModeId, line: &str, mut state: LexState) -> (Vec<Span>, LexState) {
    let mut spans = Vec::new();
    match mode {
        ModeId::Markdown => {
            if line.trim_start().starts_with('#') {
                spans.push(Span {
                    start: 0,
                    end: line.len(),
                    kind: TokenKind::Heading,
                });
            }
            return (spans, state);
        }
        ModeId::Rust | ModeId::C | ModeId::Go | ModeId::Java => {
            highlight_c_like(mode, line, &mut state, &mut spans);
            return (spans, state);
        }
        ModeId::Python | ModeId::Toml => {
            highlight_hash_lang(mode, line, &mut spans);
            return (spans, state);
        }
        ModeId::Json => {
            highlight_json(line, &mut spans);
            return (spans, state);
        }
        ModeId::Dired | ModeId::Wdired => {
            highlight_dired(line, &mut spans);
            return (spans, state);
        }
        ModeId::Compilation => {
            highlight_compilation(line, &mut spans);
            return (spans, state);
        }
        ModeId::BufferList => {
            highlight_buffer_list(line, &mut spans);
            return (spans, state);
        }
        ModeId::Fundamental | ModeId::Text | ModeId::Help => {
            return (spans, state);
        }
    }
}

fn highlight_c_like(mode: ModeId, line: &str, state: &mut LexState, spans: &mut Vec<Span>) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    if mode == ModeId::C && !state.in_block_comment {
        let trimmed = line.trim_start();
        if trimmed.starts_with('#') {
            spans.push(Span {
                start: 0,
                end: len,
                kind: TokenKind::Preprocessor,
            });
            return;
        }
    }

    let keywords = match mode {
        ModeId::Rust => RUST_KEYWORDS,
        ModeId::Go => GO_KEYWORDS,
        ModeId::Java => JAVA_KEYWORDS,
        _ => C_KEYWORDS,
    };

    while i < len {
        if state.in_raw_string {
            let start = i;
            if let Some(rel) = line[i..].find('`') {
                i += rel + 1;
                state.in_raw_string = false;
            } else {
                i = len;
            }
            spans.push(Span {
                start,
                end: i,
                kind: TokenKind::String,
            });
            continue;
        }
        if state.in_block_comment {
            let start = i;
            if let Some(rel) = line[i..].find("*/") {
                i += rel + 2;
                state.in_block_comment = false;
            } else {
                i = len;
            }
            spans.push(Span {
                start,
                end: i,
                kind: TokenKind::Comment,
            });
            continue;
        }

        let b = bytes[i];
        // Line comment
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            spans.push(Span {
                start: i,
                end: len,
                kind: TokenKind::Comment,
            });
            break;
        }
        // Block comment start
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            let start = i;
            i += 2;
            if let Some(rel) = line[i..].find("*/") {
                i += rel + 2;
            } else {
                i = len;
                state.in_block_comment = true;
            }
            spans.push(Span {
                start,
                end: i,
                kind: TokenKind::Comment,
            });
            continue;
        }
        // Go raw string literal (possibly multi-line).
        if mode == ModeId::Go && b == b'`' {
            let start = i;
            i += 1;
            if let Some(rel) = line[i..].find('`') {
                i += rel + 1;
            } else {
                i = len;
                state.in_raw_string = true;
            }
            spans.push(Span {
                start,
                end: i,
                kind: TokenKind::String,
            });
            continue;
        }
        // String or char literal
        if b == b'"'
            || (matches!(mode, ModeId::C | ModeId::Go | ModeId::Java) && b == b'\'')
        {
            let quote = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            spans.push(Span {
                start,
                end: i,
                kind: TokenKind::String,
            });
            continue;
        }
        // Number
        if b.is_ascii_digit() {
            let start = i;
            while i < len
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
            {
                i += 1;
            }
            spans.push(Span {
                start,
                end: i,
                kind: TokenKind::Number,
            });
            continue;
        }
        // Identifier / Keyword / Type
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &line[start..i];
            if keywords.contains(&word) {
                spans.push(Span {
                    start,
                    end: i,
                    kind: TokenKind::Keyword,
                });
            } else if word.starts_with(|c: char| c.is_ascii_uppercase()) && word.len() > 1 {
                spans.push(Span {
                    start,
                    end: i,
                    kind: TokenKind::Type,
                });
            }
            continue;
        }
        i += 1;
    }
}

fn highlight_hash_lang(mode: ModeId, line: &str, spans: &mut Vec<Span>) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    if mode == ModeId::Toml && line.trim_start().starts_with('[') {
        spans.push(Span {
            start: 0,
            end: len,
            kind: TokenKind::Heading,
        });
        return;
    }

    while i < len {
        let b = bytes[i];
        if b == b'#' {
            spans.push(Span {
                start: i,
                end: len,
                kind: TokenKind::Comment,
            });
            break;
        }
        if b == b'"' || b == b'\'' {
            let quote = b;
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == quote {
                    i += 1;
                    break;
                }
                i += 1;
            }
            spans.push(Span {
                start,
                end: i,
                kind: TokenKind::String,
            });
            continue;
        }
        if b.is_ascii_digit() {
            let start = i;
            while i < len
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_' || bytes[i] == b'.')
            {
                i += 1;
            }
            spans.push(Span {
                start,
                end: i,
                kind: TokenKind::Number,
            });
            continue;
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = i;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &line[start..i];
            let is_kw = match mode {
                ModeId::Python => PYTHON_KEYWORDS.contains(&word),
                ModeId::Toml => matches!(word, "true" | "false"),
                _ => false,
            };
            if is_kw {
                spans.push(Span {
                    start,
                    end: i,
                    kind: TokenKind::Keyword,
                });
            }
            continue;
        }
        i += 1;
    }
}

fn highlight_buffer_list(line: &str, spans: &mut Vec<Span>) {
    // Skip the two header rows of the `*Buffer List*` format.
    if line.starts_with("CRM") || line.starts_with("---") {
        return;
    }
    // Entry rows are `"{flags}  {name:<20} {size:>5}  {mode:<14} {file}"`:
    // the flags prefix is 3 ASCII chars + 2 spaces, so the name starts at
    // char column 5. Short names sit inside the 20-char field (padded with
    // spaces); longer names are not truncated and end at the first double
    // space (the size column separator). Dired buffer names end with `/`
    // and get the directory face, like dired entries.
    let chars: Vec<(usize, char)> = line.char_indices().collect();
    let Some(&(start, _)) = chars.get(5) else {
        return;
    };
    let rest: String = chars[5..].iter().map(|(_, c)| *c).collect();
    let short_field = rest.chars().take(20).collect::<String>();
    let name = if chars.len() > 25 && chars[25].1 != ' ' {
        // Name overflows the 20-char field: it runs until the size column.
        match rest.find("  ") {
            Some(i) => rest[..i].trim_end(),
            None => rest.trim_end(),
        }
    } else {
        short_field.trim_end()
    };
    if name.ends_with('/') {
        spans.push(Span {
            start,
            end: start + name.len(),
            kind: TokenKind::Directory,
        });
    }
}

fn highlight_dired(line: &str, spans: &mut Vec<Span>) {
    if line.starts_with("  ")
        && line.ends_with(':')
        && line.len() > 3
        && std::path::Path::new(&line[2..line.len() - 1]).is_absolute()
    {
        spans.push(Span {
            start: 0,
            end: line.len(),
            kind: TokenKind::Heading,
        });
        return;
    }
    if line.starts_with("* ") {
        spans.push(Span {
            start: 0,
            end: line.len(),
            kind: TokenKind::Keyword,
        });
        return;
    }
    if line.starts_with("D ") {
        spans.push(Span {
            start: 0,
            end: line.len(),
            kind: TokenKind::Preprocessor,
        });
        return;
    }
    if let Some(name_col) = crate::dired::entry_name_col(line)
        && name_col < line.len()
        && let Some(perms) = line.get(2..12)
    {
        if perms.starts_with('d') {
            spans.push(Span {
                start: name_col,
                end: line.len(),
                kind: TokenKind::Directory,
            });
        } else if perms.starts_with('l') {
            spans.push(Span {
                start: name_col,
                end: line.len(),
                kind: TokenKind::Number,
            });
        }
    }
}

fn highlight_compilation(_line: &str, _spans: &mut Vec<Span>) {
    // Compilation diagnostics are highlighted by the renderer using the
    // parsed `CompilationError` location spans, not by whole-line token spans.
}

fn highlight_json(line: &str, spans: &mut Vec<Span>) {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        let b = bytes[i];
        if b == b'"' {
            let start = i;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                i += 1;
            }
            spans.push(Span {
                start,
                end: i,
                kind: TokenKind::String,
            });
            continue;
        }
        if b.is_ascii_digit() || (b == b'-' && i + 1 < len && bytes[i + 1].is_ascii_digit()) {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_digit()
                    || matches!(bytes[i], b'.' | b'e' | b'E' | b'+' | b'-'))
            {
                i += 1;
            }
            spans.push(Span {
                start,
                end: i,
                kind: TokenKind::Number,
            });
            continue;
        }
        if b.is_ascii_alphabetic() {
            let start = i;
            while i < len && bytes[i].is_ascii_alphabetic() {
                i += 1;
            }
            if JSON_KEYWORDS.contains(&&line[start..i]) {
                spans.push(Span {
                    start,
                    end: i,
                    kind: TokenKind::Keyword,
                });
            }
            continue;
        }
        i += 1;
    }
}