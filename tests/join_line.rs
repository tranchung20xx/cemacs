use cemacs::editor::Editor;
use cemacs::keymap::{CommandId, KeyStroke, command_by_name};

fn editor_with(text: &str, point: usize) -> Editor {
    let mut ed = Editor::new(80, 20);
    let buf = ed.active_buffer_mut();
    buf.set_content(text);
    buf.point = point;
    ed
}

#[test]
fn join_line_joins_with_single_space_and_keeps_point_relative() {
    let mut ed = editor_with("foo\n  bar", 7); // on 'a' of bar
    ed.handle_key(KeyStroke::meta('^'));
    assert_eq!(ed.active_buffer().text.to_string(), "foo bar");
    assert_eq!(ed.active_buffer().point, 5);
}

#[test]
fn join_line_trims_trailing_and_leading_whitespace() {
    let mut ed = editor_with("foo  \t\n\t  bar", 12);
    ed.execute_command(CommandId::JoinLine, None);
    assert_eq!(ed.active_buffer().text.to_string(), "foo bar");
}

#[test]
fn join_line_empty_sides_do_not_insert_space() {
    let mut ed = editor_with("\nbar", 2);
    ed.execute_command(CommandId::JoinLine, None);
    assert_eq!(ed.active_buffer().text.to_string(), "bar");
    assert_eq!(ed.active_buffer().point, 1);

    let mut ed = editor_with("foo\n", 4);
    ed.execute_command(CommandId::JoinLine, None);
    assert_eq!(ed.active_buffer().text.to_string(), "foo");
}

#[test]
fn join_line_on_first_line_is_noop() {
    let mut ed = editor_with("foo\nbar", 1);
    ed.execute_command(CommandId::JoinLine, None);
    assert_eq!(ed.active_buffer().text.to_string(), "foo\nbar");
    assert_eq!(ed.echo_msg.as_deref(), Some("Beginning of buffer"));
}

#[test]
fn join_line_with_active_region_joins_all_lines() {
    let mut ed = editor_with("one\ntwo\nthree", 13);
    {
        let buf = ed.active_buffer_mut();
        buf.set_mark(0);
    }
    ed.execute_command(CommandId::JoinLine, None);
    assert_eq!(ed.active_buffer().text.to_string(), "one two three");
    assert!(!ed.active_buffer().mark_active);
}

#[test]
fn join_line_region_ending_at_column_zero_excludes_trailing_line() {
    let mut ed = editor_with("a\nb\nc\n", 4); // start of line "c"
    {
        let buf = ed.active_buffer_mut();
        buf.set_mark(0);
    }
    ed.execute_command(CommandId::JoinLine, None);
    assert_eq!(ed.active_buffer().text.to_string(), "a b\nc\n");
}

#[test]
fn join_line_command_alias_exists() {
    assert_eq!(command_by_name("join-line").unwrap().id, CommandId::JoinLine);
    assert_eq!(
        command_by_name("delete-indentation").unwrap().id,
        CommandId::JoinLine
    );
}
