use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};
use cemacs::modes::ModeId;

fn enter() -> KeyStroke {
    KeyStroke::new(false, false, false, Key::Enter)
}

fn editor_with(mode: ModeId, content: &str, point: usize) -> Editor {
    let mut ed = Editor::new(80, 24);
    let buf = ed.active_buffer_mut();
    buf.major_mode = mode;
    buf.set_content(content);
    buf.point = point;
    ed
}

fn type_keys(ed: &mut Editor, s: &str) {
    for c in s.chars() {
        ed.handle_key(KeyStroke::char(c));
    }
}

#[test]
fn rust_ret_after_opening_brace_indents() {
    let mut ed = editor_with(ModeId::Rust, "fn main() {", 11);
    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().text.to_string(), "fn main() {\n    ");
    assert_eq!(ed.active_buffer().point, 16);
}

#[test]
fn rust_ret_preserves_ordinary_line_indentation() {
    let content = "fn main() {\n    let x = 1;";
    let point = content.len();
    let mut ed = editor_with(ModeId::Rust, content, point);
    ed.handle_key(enter());
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "fn main() {\n    let x = 1;\n    "
    );
}

#[test]
fn rust_ret_before_closing_brace_dedents_to_opener_column() {
    let content = "fn main() {\n    foo();\n    }";
    let point = content.rfind('}').unwrap();
    let mut ed = editor_with(ModeId::Rust, content, point);
    ed.handle_key(enter());
    let text = ed.active_buffer().text.to_string();
    assert_eq!(text, "fn main() {\n    foo();\n    \n}");
    let point = ed.active_buffer().point;
    assert_eq!(&text[point..], "}");
    assert_eq!(text.as_bytes()[point - 1], b'\n');
}

#[test]
fn c_go_json_brace_and_bracket_indentation() {
    let c_content = "int main() {";
    let mut ed = editor_with(ModeId::C, c_content, c_content.len());
    ed.handle_key(enter());
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "int main() {\n    "
    );

    let c_array = "    arr[";
    let mut ed = editor_with(ModeId::C, c_array, c_array.len());
    ed.handle_key(enter());
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "    arr[\n        "
    );

    let java_content = "class Main {";
    let mut ed = editor_with(ModeId::Java, java_content, java_content.len());
    ed.handle_key(enter());
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "class Main {\n    "
    );

    let go_content = "func main() {";
    let mut ed = editor_with(ModeId::Go, go_content, go_content.len());
    ed.handle_key(enter());
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "func main() {\n    "
    );

    let json_object = "{";
    let mut ed = editor_with(ModeId::Json, json_object, json_object.len());
    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().text.to_string(), "{\n    ");

    let json_array = "    \"items\": [";
    let mut ed = editor_with(ModeId::Json, json_array, json_array.len());
    ed.handle_key(enter());
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "    \"items\": [\n        "
    );
}

#[test]
fn json_ret_before_closing_bracket_dedents() {
    let content = "    ]";
    let point = content.find(']').unwrap();
    let mut ed = editor_with(ModeId::Json, content, point);
    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().text.to_string(), "    \n]");
    let point = ed.active_buffer().point;
    assert_eq!(&ed.active_buffer().text.to_string()[point..], "]");
}

#[test]
fn python_ret_after_colon_indents() {
    let content = "if x:";
    let mut ed = editor_with(ModeId::Python, content, content.len());
    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().text.to_string(), "if x:\n    ");
}

#[test]
fn toml_ret_preserves_indentation() {
    let content = "    key = 1";
    let mut ed = editor_with(ModeId::Toml, content, content.len());
    ed.handle_key(enter());
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "    key = 1\n    "
    );
}

#[test]
fn non_programming_modes_insert_plain_newline() {
    for mode in [ModeId::Fundamental, ModeId::Text, ModeId::Markdown] {
        let content = "    indented";
        let mut ed = editor_with(mode, content, content.len());
        ed.handle_key(enter());
        assert_eq!(
            ed.active_buffer().text.to_string(),
            "    indented\n",
            "mode {mode:?} should insert a plain newline"
        );
        assert_eq!(ed.active_buffer().point, content.len() + 1);
    }
}

#[test]
fn indentation_tabs_mode_and_tab_width() {
    let mut ed = editor_with(ModeId::Rust, "fn main() {", 11);
    ed.active_buffer_mut().indent_tabs_mode = true;
    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().text.to_string(), "fn main() {\n\t");

    let mut ed = editor_with(ModeId::Rust, "fn main() {", 11);
    ed.active_buffer_mut().tab_width = 2;
    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().text.to_string(), "fn main() {\n  ");

    let mut ed = editor_with(ModeId::Rust, "fn main() {", 11);
    ed.active_buffer_mut().tab_width = 0;
    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().text.to_string(), "fn main() {\n ");
}

#[test]
fn opener_and_closer_cancel_when_both_apply() {
    let mut ed = editor_with(ModeId::Rust, "{}", 1);
    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().text.to_string(), "{\n}");
    assert_eq!(ed.active_buffer().point, 2);
}

#[test]
fn read_only_buffer_does_nothing() {
    let content = "fn main() {";
    let mut ed = editor_with(ModeId::Rust, content, content.len());
    ed.active_buffer_mut().read_only = true;
    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().text.to_string(), content);
    assert_eq!(ed.active_buffer().point, content.len());
}

#[test]
fn delete_selection_region_is_replaced_by_newline_and_indent() {
    let content = "fn main() {old";
    let mark = content.find("old").unwrap();
    let mut ed = editor_with(ModeId::Rust, content, content.len());
    ed.active_buffer_mut().set_mark(mark);
    assert!(ed.active_buffer().active_region().is_some());

    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().text.to_string(), "fn main() {\n    ");
    assert_eq!(ed.active_buffer().point, 16);
    assert!(!ed.active_buffer().mark_active);
}

#[test]
fn prefix_count_inserts_multiple_newlines_and_indent_once() {
    let mut ed = editor_with(ModeId::Rust, "fn main() {", 11);
    ed.handle_key(KeyStroke::ctrl('u'));
    ed.handle_key(KeyStroke::char('3'));
    ed.handle_key(enter());
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "fn main() {\n\n\n    "
    );
    assert_eq!(ed.active_buffer().point, 18);
}

#[test]
fn one_undo_restores_text_before_ret_and_indent() {
    let mut ed = editor_with(ModeId::Rust, "fn main() {", 11);
    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().text.to_string(), "fn main() {\n    ");

    ed.handle_key(KeyStroke::ctrl('/'));
    assert_eq!(ed.active_buffer().text.to_string(), "fn main() {");
    assert_eq!(ed.active_buffer().point, 11);
}

#[test]
fn mx_newline_and_indent_is_callable() {
    let mut ed = editor_with(ModeId::Rust, "fn main() {", 11);
    ed.handle_key(KeyStroke::meta('x'));
    type_keys(&mut ed, "newline-and-indent");
    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().text.to_string(), "fn main() {\n    ");
}

#[test]
fn c_j_and_explicit_mx_newline_remain_plain_newlines() {
    let content = "fn main() {";
    let mut ed = editor_with(ModeId::Rust, content, content.len());
    ed.handle_key(KeyStroke::ctrl('j'));
    assert_eq!(ed.active_buffer().text.to_string(), "fn main() {\n");

    let mut ed = editor_with(ModeId::Rust, content, content.len());
    ed.handle_key(KeyStroke::meta('x'));
    type_keys(&mut ed, "newline");
    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().text.to_string(), "fn main() {\n");
}
