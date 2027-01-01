use cemacs::modes::{ModeId, TokenKind};
use cemacs::syntax::{SyntaxState, highlight_line};

fn char_slice(s: &str, start: usize, end: usize) -> String {
    s.chars().skip(start).take(end.saturating_sub(start)).collect()
}

fn kinds_slices(mode: ModeId, line: &str, kind: TokenKind) -> Vec<String> {
    let (spans, _) = highlight_line(mode, line, SyntaxState::default_for_mode(mode));
    spans
        .into_iter()
        .filter(|s| s.kind == kind)
        .map(|s| char_slice(line, s.start, s.end))
        .collect()
}

#[test]
fn rust_keywords_strings_and_operators() {
    let line = "let 日本 = \"語\" + 1;";
    let keywords = kinds_slices(ModeId::Rust, line, TokenKind::Keyword);
    assert!(keywords.contains(&"let".to_string()));
    let strings = kinds_slices(ModeId::Rust, line, TokenKind::String);
    assert_eq!(strings, vec!["\"語\""]);
    let numbers = kinds_slices(ModeId::Rust, line, TokenKind::Number);
    assert_eq!(numbers, vec!["1"]);
    let (spans, _) = highlight_line(ModeId::Rust, line, SyntaxState::default_for_mode(ModeId::Rust));
    assert!(
        !spans.iter().any(|s| char_slice(line, s.start, s.end) == "+"),
        "operators must stay default"
    );
}

#[test]
fn rust_block_comments_span_lines() {
    let mode = ModeId::Rust;
    let (spans, state) = highlight_line(mode, "/* start", SyntaxState::default_for_mode(mode));
    assert!(
        spans
            .iter()
            .any(|s| s.kind == TokenKind::Comment && char_slice("/* start", s.start, s.end) == "/* start")
    );
    let next = "still */ fn x() {}";
    let (spans, _) = highlight_line(mode, next, state);
    assert!(
        spans
            .iter()
            .any(|s| s.kind == TokenKind::Comment && char_slice(next, s.start, s.end) == "still */")
    );
    assert!(kinds_slices(mode, next, TokenKind::Keyword).contains(&"fn".to_string()));
}

#[test]
fn c_preprocessor_and_keywords() {
    let line = "#include <stdio.h>";
    let (spans, _) = highlight_line(ModeId::C, line, SyntaxState::default_for_mode(ModeId::C));
    assert!(spans.iter().any(|s| s.kind == TokenKind::Preprocessor));
    let keywords = kinds_slices(ModeId::C, "int main(void) { return 0; }", TokenKind::Keyword);
    assert!(keywords.contains(&"int".to_string()));
    assert!(keywords.contains(&"return".to_string()));
    let numbers = kinds_slices(ModeId::C, "int main(void) { return 0; }", TokenKind::Number);
    assert_eq!(numbers, vec!["0"]);
}

#[test]
fn python_keywords_strings_and_comments() {
    let line = "def greet(name): return \"日\" # hi";
    let keywords = kinds_slices(ModeId::Python, line, TokenKind::Keyword);
    assert!(keywords.contains(&"def".to_string()));
    assert!(keywords.contains(&"return".to_string()));
    let strings = kinds_slices(ModeId::Python, line, TokenKind::String);
    assert_eq!(strings, vec!["\"日\""]);
    let comments = kinds_slices(ModeId::Python, line, TokenKind::Comment);
    assert_eq!(comments, vec!["# hi"]);
}

#[test]
fn markdown_heading() {
    let line = "## 見出し";
    let headings = kinds_slices(ModeId::Markdown, line, TokenKind::Heading);
    assert!(headings.iter().any(|h| h.contains("見出し")));
    assert!(kinds_slices(ModeId::Markdown, "plain text", TokenKind::Heading).is_empty());
}

#[test]
fn json_strings_numbers_and_literals() {
    let line = "{\"key\": \"value\", \"n\": 12, \"ok\": true}";
    let strings = kinds_slices(ModeId::Json, line, TokenKind::String);
    assert!(strings.contains(&"\"key\"".to_string()));
    assert!(strings.contains(&"\"value\"".to_string()));
    let numbers = kinds_slices(ModeId::Json, line, TokenKind::Number);
    assert_eq!(numbers, vec!["12"]);
    let keywords = kinds_slices(ModeId::Json, line, TokenKind::Keyword);
    assert!(keywords.contains(&"true".to_string()));
}

#[test]
fn toml_embedded_grammar_highlights() {
    let line = "title = \"日\"";
    let strings = kinds_slices(ModeId::Toml, line, TokenKind::String);
    assert_eq!(strings, vec!["\"日\""]);
    assert_eq!(
        kinds_slices(ModeId::Toml, "count = 3", TokenKind::Number),
        vec!["3"]
    );
    assert!(
        kinds_slices(ModeId::Toml, "flag = true", TokenKind::Keyword)
            .contains(&"true".to_string())
    );
    let headings = kinds_slices(ModeId::Toml, "[section]", TokenKind::Heading);
    assert!(!headings.is_empty());
}

#[test]
fn special_modes_keep_builtin_highlighters() {
    let line = "  -rw-r--r--        1 Dec 30 09:00 file.txt";
    let (spans, state) = highlight_line(ModeId::Dired, line, SyntaxState::default_for_mode(ModeId::Dired));
    assert!(matches!(state, SyntaxState::Builtin(_)));
    assert!(spans.is_empty() || spans.iter().all(|s| s.end <= line.chars().count()));
    let header = "  /tmp:";
    let (spans, _) = highlight_line(ModeId::Dired, header, SyntaxState::default_for_mode(ModeId::Dired));
    assert!(spans.iter().any(|s| s.kind == TokenKind::Heading));
}

#[test]
fn malformed_lines_do_not_panic_and_fresh_state_recovers() {
    let mode = ModeId::Rust;
    for malformed in ["let s = \"unterminated", "let r = r#\"unterminated", "/* unterminated"] {
        let _ = highlight_line(mode, malformed, SyntaxState::default_for_mode(mode));
        let good = "let value = 42;";
        let (spans, state) = highlight_line(mode, good, SyntaxState::default_for_mode(mode));
        assert!(matches!(state, SyntaxState::Syntect { .. }));
        assert!(
            spans
                .iter()
                .any(|s| s.kind == TokenKind::Keyword && char_slice(good, s.start, s.end) == "let"),
            "malformed line {malformed:?} poisoned a fresh state"
        );
    }
}

#[test]
fn builtin_state_switching_to_and_from_syntect_is_safe() {
    let rust_state = SyntaxState::default_for_mode(ModeId::Rust);
    let (_, builtin_state) = highlight_line(ModeId::Dired, "/tmp", rust_state);
    assert!(matches!(builtin_state, SyntaxState::Builtin(_)));
    let (spans, state) = highlight_line(ModeId::Rust, "fn main() {}", builtin_state);
    assert!(matches!(state, SyntaxState::Syntect { .. }));
    assert!(
        spans
            .iter()
            .any(|s| s.kind == TokenKind::Keyword && char_slice("fn main() {}", s.start, s.end) == "fn")
    );
}

#[test]
fn embedded_toml_dump_is_loadable_and_highlights_utf8() {
    let line = "name = \"日本\" # 注";
    let strings = kinds_slices(ModeId::Toml, line, TokenKind::String);
    assert_eq!(strings, vec!["\"日本\""]);
    let comments = kinds_slices(ModeId::Toml, line, TokenKind::Comment);
    assert!(comments.iter().any(|c| c.contains("注")));
}

#[test]
fn all_programming_modes_use_syntect_states() {
    for mode in [
        ModeId::Rust,
        ModeId::C,
        ModeId::Cpp,
        ModeId::Go,
        ModeId::Java,
        ModeId::Python,
        ModeId::Markdown,
        ModeId::Json,
        ModeId::Toml,
    ] {
        let state = SyntaxState::default_for_mode(mode);
        assert!(
            matches!(state, SyntaxState::Syntect { .. }),
            "{mode:?} did not select a syntect syntax"
        );
    }
}

#[test]
fn c_and_cpp_use_distinct_syntect_grammars_and_extensions() {
    use std::path::Path;

    let c_line = "class Foo { return 0; };";
    let c_keywords = kinds_slices(ModeId::C, c_line, TokenKind::Keyword);
    assert!(c_keywords.contains(&"return".to_string()));
    assert!(!c_keywords.contains(&"class".to_string()));

    let cpp_line = "namespace ns { class Foo { }; }";
    let cpp_keywords = kinds_slices(ModeId::Cpp, cpp_line, TokenKind::Keyword);
    assert!(cpp_keywords.contains(&"namespace".to_string()));
    assert!(cpp_keywords.contains(&"class".to_string()));

    for (name, expected) in [
        ("main.c", ModeId::C),
        ("main.h", ModeId::C),
        ("main.cpp", ModeId::Cpp),
        ("main.cc", ModeId::Cpp),
        ("main.cxx", ModeId::Cpp),
        ("main.hpp", ModeId::Cpp),
        ("main.hh", ModeId::Cpp),
    ] {
        assert_eq!(
            cemacs::modes::detect_mode(Some(Path::new(name)), ""),
            expected,
            "{name}"
        );
    }
    assert_eq!(ModeId::C.name(), "C");
    assert_eq!(ModeId::Cpp.name(), "C++");
    assert_eq!(ModeId::Cpp.comment_prefix(), Some("//"));
    assert!(ModeId::Cpp.keywords().contains(&"class"));
}
