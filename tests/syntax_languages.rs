use std::path::Path;

use cemacs::modes::{ModeId, TokenKind, detect_mode};
use cemacs::syntax::{SyntaxState, highlight_line};

fn has_kind(mode: ModeId, line: &str, kind: TokenKind) -> bool {
    let (spans, _) = highlight_line(mode, line, SyntaxState::default_for_mode(mode));
    spans.iter().any(|s| s.kind == kind)
}

#[test]
fn detects_common_language_extensions_and_shebangs() {
    let cases = [
        ("a.yaml", ModeId::Yaml),
        ("a.yml", ModeId::Yaml),
        ("a.sh", ModeId::Shell),
        ("a.bash", ModeId::Shell),
        ("a.js", ModeId::JavaScript),
        ("a.jsx", ModeId::JavaScript),
        ("a.ts", ModeId::TypeScript),
        ("a.tsx", ModeId::TypeScript),
        ("a.html", ModeId::Html),
        ("a.xml", ModeId::Xml),
        ("a.css", ModeId::Css),
        ("a.sql", ModeId::Sql),
        ("a.cs", ModeId::CSharp),
        ("a.rb", ModeId::Ruby),
        ("a.php", ModeId::Php),
    ];
    for (name, expected) in cases {
        assert_eq!(detect_mode(Some(Path::new(name)), ""), expected, "{name}");
    }
    assert_eq!(detect_mode(None, "#!/usr/bin/env node\n"), ModeId::JavaScript);
    assert_eq!(detect_mode(None, "#!/bin/bash\n"), ModeId::Shell);
    assert_eq!(detect_mode(None, "#!/usr/bin/env ruby\n"), ModeId::Ruby);
}

#[test]
fn new_language_grammars_highlight_representative_lines() {
    assert!(has_kind(ModeId::Yaml, "key: value # note", TokenKind::Comment));
    assert!(has_kind(
        ModeId::Shell,
        "if true; then echo \"hi\"; fi # done",
        TokenKind::Keyword
    ));
    assert!(has_kind(
        ModeId::JavaScript,
        "const x = \"hi\"; // note",
        TokenKind::Keyword
    ));
    assert!(has_kind(
        ModeId::TypeScript,
        "const x: string = \"hi\";",
        TokenKind::Keyword
    ));
    assert!(has_kind(
        ModeId::Html,
        "<div class=\"x\">hi</div>",
        TokenKind::String
    ));
    assert!(has_kind(ModeId::Xml, "<node attr=\"x\"/>", TokenKind::String));
    assert!(has_kind(ModeId::Css, "a { color: red; } /* note */", TokenKind::Comment));
    assert!(has_kind(
        ModeId::Sql,
        "SELECT * FROM t WHERE id = 1;",
        TokenKind::Keyword
    ));
    assert!(has_kind(
        ModeId::CSharp,
        "public class Foo { }",
        TokenKind::Keyword
    ));
    assert!(has_kind(ModeId::Ruby, "def foo; end # note", TokenKind::Keyword));
    assert!(has_kind(
        ModeId::Php,
        "<?php function foo() { return 1; } // note",
        TokenKind::Keyword
    ));
}
