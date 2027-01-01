use std::path::Path;

use cemacs::modes::{ModeId, TokenKind, detect_mode};
use cemacs::syntax::{SyntaxState, highlight_line};

#[test]
fn go_extension_detection_and_mode_metadata() {
    assert_eq!(detect_mode(Some(Path::new("main.go")), ""), ModeId::Go);
    assert_eq!(detect_mode(Some(Path::new("MAIN.GO")), ""), ModeId::Go);
    assert_eq!(ModeId::Go.name(), "Go");
    assert_eq!(ModeId::Go.comment_prefix(), Some("//"));
}

#[test]
fn go_highlighting_keywords_comments_strings_and_runes() {
    let line = "func main() { // hi";
    let (spans, _) = highlight_line(ModeId::Go, line, SyntaxState::default_for_mode(ModeId::Go));
    assert!(
        spans
            .iter()
            .any(|s| s.kind == TokenKind::Keyword && &line[s.start..s.end] == "func")
    );
    assert!(
        spans
            .iter()
            .any(|s| s.kind == TokenKind::Comment && &line[s.start..s.end] == "// hi")
    );

    let line = "s := \"hi\" + `raw` + 'x'";
    let (spans, _) = highlight_line(ModeId::Go, line, SyntaxState::default_for_mode(ModeId::Go));
    let strings: Vec<&str> = spans
        .iter()
        .filter(|s| s.kind == TokenKind::String)
        .map(|s| &line[s.start..s.end])
        .collect();
    assert_eq!(strings, vec!["\"hi\"", "`raw`", "'x'"]);
}

#[test]
fn go_raw_strings_span_lines() {
    let line = "x := `line1";
    let (spans, state) = highlight_line(ModeId::Go, line, SyntaxState::default_for_mode(ModeId::Go));
    assert!(
        spans
            .iter()
            .any(|s| s.kind == TokenKind::String && &line[s.start..s.end] == "`line1")
    );

    let next = "line2` + y";
    let (spans, _state) = highlight_line(ModeId::Go, next, state);
    assert!(
        spans
            .iter()
            .any(|s| s.kind == TokenKind::String && &next[s.start..s.end] == "line2`")
    );
}
