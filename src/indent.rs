use crate::modes::ModeId;

/// Compute the indentation to insert after a newline inserted at
/// `point_in_line` in the current logical `line`.
pub fn indentation_for_newline(
    mode: ModeId,
    line: &str,
    point_in_line: usize,
    tab_width: usize,
    indent_tabs_mode: bool,
) -> String {
    let point = line
        .char_indices()
        .nth(point_in_line)
        .map(|(i, _)| i)
        .unwrap_or(line.len());
    let before = &line[..point];
    let after = &line[point..];

    let leading_len = line
        .bytes()
        .take_while(|b| *b == b' ' || *b == b'\t')
        .count();
    let leading = &line[..leading_len];
    if line.trim().is_empty() {
        return leading.to_string();
    }

    let mut indent = leading.to_string();
    match mode {
        ModeId::Rust
        | ModeId::C
        | ModeId::Cpp
        | ModeId::CSharp
        | ModeId::Go
        | ModeId::Java
        | ModeId::JavaScript
        | ModeId::TypeScript
        | ModeId::Php
        | ModeId::Css
        | ModeId::Json => {
            if ends_with_opener(before.trim_end()) {
                indent.push_str(&indent_unit(tab_width, indent_tabs_mode));
            }
            if starts_with_closer(after.trim_start()) {
                dedent(&mut indent, tab_width);
            }
        }
        ModeId::Python => {
            if before.trim_end().ends_with(':') {
                indent.push_str(&indent_unit(tab_width, indent_tabs_mode));
            }
        }
        ModeId::Toml => {}
        _ => return leading.to_string(),
    }
    indent
}

fn ends_with_opener(text: &str) -> bool {
    matches!(text.chars().last(), Some('{' | '(' | '['))
}

fn starts_with_closer(text: &str) -> bool {
    matches!(text.chars().next(), Some('}' | ')' | ']'))
}

fn indent_unit(tab_width: usize, indent_tabs_mode: bool) -> String {
    if indent_tabs_mode {
        "\t".to_string()
    } else {
        " ".repeat(tab_width.max(1))
    }
}

fn dedent(indent: &mut String, tab_width: usize) {
    if indent.ends_with('\t') {
        indent.pop();
        return;
    }
    let mut removed = 0;
    let max_spaces = tab_width.max(1);
    while removed < max_spaces && indent.ends_with(' ') {
        indent.pop();
        removed += 1;
    }
}
