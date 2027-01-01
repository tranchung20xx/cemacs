use std::path::Path;

use cemacs::modes::{ModeId, TokenKind, detect_mode};
use cemacs::syntax::{SyntaxState, highlight_line};

#[test]
fn java_extension_detection_and_mode_metadata() {
    assert_eq!(detect_mode(Some(Path::new("Main.java")), ""), ModeId::Java);
    assert_eq!(detect_mode(Some(Path::new("MAIN.JAVA")), ""), ModeId::Java);
    assert_eq!(ModeId::Java.name(), "Java");
    assert_eq!(ModeId::Java.comment_prefix(), Some("//"));
    assert!(ModeId::Java.auto_indents_on_ret());
    assert!(ModeId::Java.keywords().contains(&"class"));
    assert!(ModeId::Java.keywords().contains(&"record"));
}

#[test]
fn java_highlighting_keywords_comments_strings_and_chars() {
    let line = "public class Main { // hi";
    let (spans, _) = highlight_line(ModeId::Java, line, SyntaxState::default_for_mode(ModeId::Java));
    assert!(
        spans
            .iter()
            .any(|s| s.kind == TokenKind::Keyword && &line[s.start..s.end] == "public")
    );
    assert!(
        spans
            .iter()
            .any(|s| s.kind == TokenKind::Keyword && &line[s.start..s.end] == "class")
    );
    assert!(
        spans
            .iter()
            .any(|s| s.kind == TokenKind::Type && &line[s.start..s.end] == "Main")
    );
    assert!(
        spans
            .iter()
            .any(|s| s.kind == TokenKind::Comment && &line[s.start..s.end] == "// hi")
    );

    let line = "char c = '\\n'; String s = \"hi\\\"there\";";
    let (spans, _) = highlight_line(ModeId::Java, line, SyntaxState::default_for_mode(ModeId::Java));
    let strings: Vec<&str> = spans
        .iter()
        .filter(|s| s.kind == TokenKind::String)
        .map(|s| &line[s.start..s.end])
        .collect();
    assert_eq!(strings, vec!["'\\n'", "\"hi\\\"there\""]);
}

#[test]
fn java_block_comments_span_lines() {
    let line = "int x; /* start";
    let (spans, state) = highlight_line(ModeId::Java, line, SyntaxState::default_for_mode(ModeId::Java));
    assert!(
        spans
            .iter()
            .any(|s| s.kind == TokenKind::Comment && &line[s.start..s.end] == "/* start")
    );

    let next = "still comment */ return x;";
    let (spans, _state) = highlight_line(ModeId::Java, next, state);
    assert!(
        spans
            .iter()
            .any(|s| s.kind == TokenKind::Comment && &next[s.start..s.end] == "still comment */")
    );
    assert!(
        spans
            .iter()
            .any(|s| s.kind == TokenKind::Keyword && &next[s.start..s.end] == "return")
    );
}
