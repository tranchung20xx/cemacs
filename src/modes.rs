use std::path::Path;

pub use crate::theme::Theme;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ModeId {
    #[default]
    Fundamental,
    Text,
    Rust,
    C,
    Cpp,
    Go,
    Java,
    Python,
    Markdown,
    Json,
    Toml,
    Yaml,
    Shell,
    JavaScript,
    TypeScript,
    Html,
    Xml,
    Css,
    Sql,
    CSharp,
    Ruby,
    Php,
    Help,
    BufferList,
    Dired,
    Wdired,
    Compilation,
}

struct ModeSpec {
    name: &'static str,
    doc: &'static str,
    comment_prefix: Option<&'static str>,
    syntax_name: Option<&'static str>,
    auto_indent: bool,
    editable: bool,
    keywords: &'static [&'static str],
}

const MODE_SPECS: &[ModeSpec] = &[
    ModeSpec { name: "Fundamental", doc: "Basic major mode with no special syntax highlighting.", comment_prefix: None, syntax_name: None, auto_indent: false, editable: true, keywords: &[] },
    ModeSpec { name: "Text", doc: "Major mode for editing plain text.", comment_prefix: None, syntax_name: None, auto_indent: false, editable: true, keywords: &[] },
    ModeSpec { name: "Rust", doc: "Major mode for editing Rust source code.", comment_prefix: Some("//"), syntax_name: Some("Rust"), auto_indent: true, editable: true, keywords: RUST_KEYWORDS },
    ModeSpec { name: "C", doc: "Major mode for editing C source code.", comment_prefix: Some("//"), syntax_name: Some("C"), auto_indent: true, editable: true, keywords: C_KEYWORDS },
    ModeSpec { name: "C++", doc: "Major mode for editing C++ source code.", comment_prefix: Some("//"), syntax_name: Some("C++"), auto_indent: true, editable: true, keywords: C_KEYWORDS },
    ModeSpec { name: "Go", doc: "Major mode for editing Go source code.", comment_prefix: Some("//"), syntax_name: Some("Go"), auto_indent: true, editable: true, keywords: GO_KEYWORDS },
    ModeSpec { name: "Java", doc: "Major mode for editing Java source code.", comment_prefix: Some("//"), syntax_name: Some("Java"), auto_indent: true, editable: true, keywords: JAVA_KEYWORDS },
    ModeSpec { name: "Python", doc: "Major mode for editing Python source code.", comment_prefix: Some("#"), syntax_name: Some("Python"), auto_indent: true, editable: true, keywords: PYTHON_KEYWORDS },
    ModeSpec { name: "Markdown", doc: "Major mode for editing Markdown documents.", comment_prefix: None, syntax_name: Some("Markdown"), auto_indent: false, editable: true, keywords: &[] },
    ModeSpec { name: "JSON", doc: "Major mode for editing JSON files.", comment_prefix: None, syntax_name: Some("JSON"), auto_indent: true, editable: true, keywords: JSON_KEYWORDS },
    ModeSpec { name: "TOML", doc: "Major mode for editing TOML files.", comment_prefix: Some("#"), syntax_name: Some("TOML"), auto_indent: true, editable: true, keywords: &[] },
    ModeSpec { name: "YAML", doc: "Major mode for editing YAML files.", comment_prefix: Some("#"), syntax_name: Some("YAML"), auto_indent: false, editable: true, keywords: YAML_KEYWORDS },
    ModeSpec { name: "Shell", doc: "Major mode for editing shell scripts.", comment_prefix: Some("#"), syntax_name: Some("Bourne Again Shell (bash)"), auto_indent: false, editable: true, keywords: SHELL_KEYWORDS },
    ModeSpec { name: "JavaScript", doc: "Major mode for editing JavaScript source code.", comment_prefix: Some("//"), syntax_name: Some("JavaScript"), auto_indent: true, editable: true, keywords: JS_KEYWORDS },
    ModeSpec { name: "TypeScript", doc: "Major mode for editing TypeScript source code.", comment_prefix: Some("//"), syntax_name: Some("JavaScript"), auto_indent: true, editable: true, keywords: TS_KEYWORDS },
    ModeSpec { name: "HTML", doc: "Major mode for editing HTML documents.", comment_prefix: None, syntax_name: Some("HTML"), auto_indent: false, editable: true, keywords: HTML_KEYWORDS },
    ModeSpec { name: "XML", doc: "Major mode for editing XML documents.", comment_prefix: None, syntax_name: Some("XML"), auto_indent: false, editable: true, keywords: &[] },
    ModeSpec { name: "CSS", doc: "Major mode for editing CSS stylesheets.", comment_prefix: None, syntax_name: Some("CSS"), auto_indent: true, editable: true, keywords: CSS_KEYWORDS },
    ModeSpec { name: "SQL", doc: "Major mode for editing SQL.", comment_prefix: Some("--"), syntax_name: Some("SQL"), auto_indent: false, editable: true, keywords: SQL_KEYWORDS },
    ModeSpec { name: "C#", doc: "Major mode for editing C# source code.", comment_prefix: Some("//"), syntax_name: Some("C#"), auto_indent: true, editable: true, keywords: CSHARP_KEYWORDS },
    ModeSpec { name: "Ruby", doc: "Major mode for editing Ruby source code.", comment_prefix: Some("#"), syntax_name: Some("Ruby"), auto_indent: false, editable: true, keywords: RUBY_KEYWORDS },
    ModeSpec { name: "PHP", doc: "Major mode for editing PHP source code.", comment_prefix: Some("//"), syntax_name: Some("PHP Source"), auto_indent: true, editable: true, keywords: PHP_KEYWORDS },
    ModeSpec { name: "Help", doc: "Read-only major mode for viewing help buffers.", comment_prefix: None, syntax_name: None, auto_indent: false, editable: false, keywords: &[] },
    ModeSpec { name: "Buffer Menu", doc: "Buffer listing mode (press RET to switch, k to kill, q to quit).", comment_prefix: None, syntax_name: None, auto_indent: false, editable: false, keywords: &[] },
    ModeSpec { name: "Dired", doc: "Directory editor (RET/f open, m mark, d flag, x delete, R rename, C copy, + mkdir, C-x C-q wdired).", comment_prefix: None, syntax_name: None, auto_indent: false, editable: false, keywords: &[] },
    ModeSpec { name: "WDired", doc: "Writable Dired (edit filenames/perms/symlinks, C-x C-s / C-c C-c to commit, C-c C-k / C-c ESC to abort).", comment_prefix: None, syntax_name: None, auto_indent: false, editable: false, keywords: &[] },
    ModeSpec { name: "Compilation", doc: "Compilation output (RET jump to error, n/p next/prev error, g recompile, k kill, q quit).", comment_prefix: None, syntax_name: None, auto_indent: false, editable: false, keywords: &[] },
];

impl ModeId {
    fn spec(self) -> &'static ModeSpec {
        let idx = self as usize;
        debug_assert!(idx < MODE_SPECS.len());
        &MODE_SPECS[idx]
    }

    pub fn name(self) -> &'static str {
        self.spec().name
    }

    pub fn doc(self) -> &'static str {
        self.spec().doc
    }

    pub fn comment_prefix(self) -> Option<&'static str> {
        self.spec().comment_prefix
    }

    pub fn auto_indents_on_ret(self) -> bool {
        self.spec().auto_indent
    }

    pub fn keywords(self) -> &'static [&'static str] {
        self.spec().keywords
    }

    pub fn syntax_name(self) -> Option<&'static str> {
        self.spec().syntax_name
    }

    pub fn is_editable_text(self) -> bool {
        self.spec().editable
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
                "c" | "h" => return ModeId::C,
                "cc" | "cpp" | "cxx" | "hpp" | "hh" => return ModeId::Cpp,
                "cs" => return ModeId::CSharp,
                "go" => return ModeId::Go,
                "java" => return ModeId::Java,
                "py" | "pyi" => return ModeId::Python,
                "rb" => return ModeId::Ruby,
                "php" => return ModeId::Php,
                "js" | "jsx" | "mjs" | "cjs" => return ModeId::JavaScript,
                "ts" | "tsx" => return ModeId::TypeScript,
                "sh" | "bash" | "zsh" => return ModeId::Shell,
                "html" | "htm" => return ModeId::Html,
                "xml" => return ModeId::Xml,
                "css" => return ModeId::Css,
                "sql" => return ModeId::Sql,
                "yaml" | "yml" => return ModeId::Yaml,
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
    {
        if first.contains("python") {
            return ModeId::Python;
        }
        if first.contains("bash") || first.contains("/sh") || first.contains("zsh") {
            return ModeId::Shell;
        }
        if first.contains("ruby") {
            return ModeId::Ruby;
        }
        if first.contains("node") {
            return ModeId::JavaScript;
        }
        if first.contains("php") {
            return ModeId::Php;
        }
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
    pub start: usize, // char offset inside the line
    pub end: usize,
    pub kind: TokenKind,
}

/// Highlight built-in special modes (Dired/Wdired, BufferList, Compilation).
/// Language modes are highlighted by `crate::syntax` using syntect.
pub fn highlight_builtin_line(mode: ModeId, line: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    match mode {
        ModeId::Dired | ModeId::Wdired => highlight_dired(line, &mut spans),
        ModeId::BufferList => highlight_buffer_list(line, &mut spans),
        ModeId::Compilation | ModeId::Fundamental | ModeId::Text | ModeId::Help => {}
        _ => {}
    }
    spans
}

fn highlight_buffer_list(line: &str, spans: &mut Vec<Span>) {
    // Skip the two header rows of the `*Buffer List*` format.
    if line.starts_with("CRM") || line.starts_with("---") {
        return;
    }
    // Entry rows are `"{flags}  {name:<20} {size:>5}  {mode:<14} {file}"`:
    // the name starts at char column 5. Dired buffer names end with `/` and
    // get the directory face.
    let chars: Vec<char> = line.chars().collect();
    if chars.len() <= 5 {
        return;
    }
    let rest: String = chars[5..].iter().collect();
    let short_field: String = rest.chars().take(20).collect();
    let name: String = if chars.len() > 25 && chars[25] != ' ' {
        match rest.find("  ") {
            Some(i) => rest[..i].trim_end().to_string(),
            None => rest.trim_end().to_string(),
        }
    } else {
        short_field.trim_end().to_string()
    };
    if name.ends_with('/') {
        spans.push(Span {
            start: 5,
            end: 5 + name.chars().count(),
            kind: TokenKind::Directory,
        });
    }
}

fn highlight_dired(line: &str, spans: &mut Vec<Span>) {
    let chars: Vec<char> = line.chars().collect();
    let char_len = chars.len();
    if char_len > 3
        && line.starts_with("  ")
        && line.ends_with(':')
        && {
            let path: String = chars[2..char_len - 1].iter().collect();
            std::path::Path::new(&path).is_absolute()
        }
    {
        spans.push(Span {
            start: 0,
            end: char_len,
            kind: TokenKind::Heading,
        });
        return;
    }
    if line.starts_with("* ") {
        spans.push(Span {
            start: 0,
            end: char_len,
            kind: TokenKind::Keyword,
        });
        return;
    }
    if line.starts_with("D ") {
        spans.push(Span {
            start: 0,
            end: char_len,
            kind: TokenKind::Preprocessor,
        });
        return;
    }
    if let Some(name_col) = crate::dired::entry_name_col(line)
        && name_col < char_len
        && char_len >= 12
    {
        let perms: String = chars[2..12].iter().collect();
        if perms.starts_with('d') {
            spans.push(Span {
                start: name_col,
                end: char_len,
                kind: TokenKind::Directory,
            });
        } else if perms.starts_with('l') {
            spans.push(Span {
                start: name_col,
                end: char_len,
                kind: TokenKind::Number,
            });
        }
    }
}

// TODO: check if it not affect to syntax highlighting, if not, remove it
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

const YAML_KEYWORDS: &[&str] = &["true", "false", "null", "yes", "no", "on", "off"];

const SHELL_KEYWORDS: &[&str] = &[
    "if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac",
    "in", "function", "return", "export", "local", "readonly", "cd", "echo", "exit", "set",
    "unset", "shift", "test", "source", "alias",
];

const JS_KEYWORDS: &[&str] = &[
    "async", "await", "break", "case", "catch", "class", "const", "continue", "debugger",
    "default", "delete", "do", "else", "export", "extends", "finally", "for", "function", "if",
    "import", "in", "instanceof", "let", "new", "return", "static", "super", "switch", "this",
    "throw", "try", "typeof", "var", "void", "while", "with", "yield", "true", "false", "null",
    "undefined", "of",
];

const TS_KEYWORDS: &[&str] = &[
    "abstract", "any", "as", "async", "await", "boolean", "break", "case", "catch", "class",
    "const", "constructor", "continue", "declare", "default", "delete", "do", "else", "enum",
    "export", "extends", "false", "finally", "for", "from", "function", "get", "if", "implements",
    "import", "in", "infer", "instanceof", "interface", "is", "keyof", "let", "namespace", "never",
    "new", "null", "number", "of", "private", "protected", "public", "readonly", "return", "set",
    "static", "string", "super", "switch", "symbol", "this", "throw", "true", "try", "type",
    "typeof", "undefined", "unknown", "var", "void", "while", "yield",
];

const HTML_KEYWORDS: &[&str] = &[
    "html", "head", "body", "div", "span", "a", "p", "img", "script", "style", "link", "meta",
    "title", "ul", "ol", "li", "table", "tr", "td", "th", "form", "input", "button", "section",
    "article", "header", "footer", "main", "nav", "class", "id", "href", "src",
];

const CSS_KEYWORDS: &[&str] = &[
    "color", "background", "background-color", "margin", "padding", "border", "display", "position",
    "width", "height", "font", "font-size", "font-weight", "flex", "grid", "align-items",
    "justify-content", "top", "left", "right", "bottom", "z-index", "overflow", "opacity",
];

const SQL_KEYWORDS: &[&str] = &[
    "SELECT", "FROM", "WHERE", "INSERT", "INTO", "VALUES", "UPDATE", "SET", "DELETE", "CREATE",
    "TABLE", "DROP", "ALTER", "INDEX", "VIEW", "JOIN", "LEFT", "RIGHT", "INNER", "OUTER", "ON",
    "AS", "AND", "OR", "NOT", "NULL", "IS", "IN", "ORDER", "BY", "GROUP", "HAVING", "LIMIT",
    "DISTINCT", "UNION", "PRIMARY", "KEY", "FOREIGN", "REFERENCES",
];

const CSHARP_KEYWORDS: &[&str] = &[
    "abstract", "as", "async", "await", "base", "bool", "break", "byte", "case", "catch", "char",
    "checked", "class", "const", "continue", "decimal", "default", "delegate", "do", "double",
    "else", "enum", "event", "explicit", "extern", "false", "finally", "fixed", "float", "for",
    "foreach", "get", "if", "implicit", "in", "int", "interface", "internal", "is", "lock",
    "long", "namespace", "new", "null", "object", "operator", "out", "override", "params",
    "private", "protected", "public", "readonly", "record", "ref", "return", "sealed", "set",
    "short", "sizeof", "static", "string", "struct", "switch", "this", "throw", "true", "try",
    "typeof", "uint", "ulong", "using", "var", "virtual", "void", "while", "yield",
];

const RUBY_KEYWORDS: &[&str] = &[
    "alias", "and", "begin", "break", "case", "class", "def", "defined?", "do", "else", "elsif",
    "end", "ensure", "false", "for", "if", "in", "module", "next", "nil", "not", "or", "redo",
    "rescue", "retry", "return", "self", "super", "then", "true", "undef", "unless", "until",
    "when", "while", "yield",
];

const PHP_KEYWORDS: &[&str] = &[
    "abstract", "and", "array", "as", "break", "callable", "case", "catch", "class", "clone",
    "const", "continue", "declare", "default", "do", "echo", "else", "elseif", "empty", "enum",
    "extends", "false", "final", "finally", "fn", "for", "foreach", "function", "global", "if",
    "implements", "include", "include_once", "instanceof", "interface", "isset", "match",
    "namespace", "new", "null", "or", "private", "protected", "public", "readonly", "require",
    "require_once", "return", "static", "switch", "throw", "trait", "true", "try", "unset", "use",
    "var", "while", "yield",
];