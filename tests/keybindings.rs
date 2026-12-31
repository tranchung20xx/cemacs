use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};
use cemacs::modes::ModeId;

#[test]
fn ctrl_backspace_kills_word_like_m_del() {
    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("hello world");
        buf.point = buf.text.len();
    }
    ed.handle_key(KeyStroke::new(true, false, false, Key::Backspace));
    assert_eq!(ed.active_buffer().text.to_string(), "hello ");
    assert_eq!(ed.active_buffer().point, 6);
}

#[test]
fn ctrl_meta_f_and_b_move_by_word() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("hello world");
    ed.active_buffer_mut().point = 0;

    ed.handle_key(KeyStroke::ctrl_meta('f'));
    assert_eq!(ed.active_buffer().point, 5);
    ed.handle_key(KeyStroke::ctrl_meta('f'));
    assert_eq!(ed.active_buffer().point, 11);
    ed.handle_key(KeyStroke::ctrl_meta('b'));
    assert_eq!(ed.active_buffer().point, 6);
}

fn press_ctrl_x_semicolon(ed: &mut Editor) {
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl(';'));
}

#[test]
fn plain_ctrl_semicolon_no_longer_comments() {
    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.major_mode = ModeId::Rust;
        buf.set_content("fn main() {}\n");
        buf.point = 0;
    }
    ed.handle_key(KeyStroke::ctrl(';'));
    assert_eq!(ed.active_buffer().text.to_string(), "fn main() {}\n");
}

#[test]
fn meta_angle_brackets_move_to_buffer_bounds() {
    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("abc\ndef\n");
        buf.point = 3;
    }
    ed.handle_key(KeyStroke::meta('<'));
    assert_eq!(ed.active_buffer().point, 0);
    ed.handle_key(KeyStroke::meta('>'));
    assert_eq!(ed.active_buffer().point, 8);
}

#[test]
fn unbound_key_after_prefix_passes_through_to_self_insert() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("");
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char('z'));
    assert_eq!(ed.active_buffer().text.to_string(), "z");
}

#[test]
fn ctrl_x_ctrl_semicolon_toggles_comment_on_current_line() {
    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.major_mode = ModeId::Rust;
        buf.set_content("fn main() {\n    let x = 1;\n}\n");
        buf.point = 4;
    }

    press_ctrl_x_semicolon(&mut ed);
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "// fn main() {\n    let x = 1;\n}\n"
    );

    press_ctrl_x_semicolon(&mut ed);
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "fn main() {\n    let x = 1;\n}\n"
    );
}

#[test]
fn ctrl_x_ctrl_semicolon_toggles_comment_on_region_lines() {
    let mut ed = Editor::new(80, 24);
    {
        let buf = ed.active_buffer_mut();
        buf.major_mode = ModeId::Rust;
        buf.set_content("aa\nbb\ncc\n");
        buf.point = 0;
        buf.set_mark(6);
    }

    press_ctrl_x_semicolon(&mut ed);
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "// aa\n// bb\ncc\n"
    );

    press_ctrl_x_semicolon(&mut ed);
    assert_eq!(ed.active_buffer().text.to_string(), "aa\nbb\ncc\n");
}

#[test]
fn ctrl_x_ctrl_semicolon_prompts_for_missing_comment_syntax() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("plain");
    press_ctrl_x_semicolon(&mut ed);
    assert_eq!(
        ed.minibuffer.as_ref().map(|m| m.mode),
        Some(cemacs::minibuffer::MinibufferMode::CommentPrefix)
    );
    ed.handle_key(KeyStroke::ctrl('g'));
    assert_eq!(ed.active_buffer().text.to_string(), "plain");
}

fn type_keys(ed: &mut Editor, s: &str) {
    for c in s.chars() {
        ed.handle_key(KeyStroke::char(c));
    }
}

#[test]
fn ctrl_question_mark_redoes_after_ctrl_slash() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("");
    type_keys(&mut ed, "abc");
    assert_eq!(ed.active_buffer().point, 3);

    ed.handle_key(KeyStroke::ctrl('/'));
    assert_eq!(ed.active_buffer().text.to_string(), "");
    assert_eq!(ed.active_buffer().point, 0);

    ed.handle_key(KeyStroke::ctrl('?'));
    assert_eq!(ed.active_buffer().text.to_string(), "abc");
    assert_eq!(ed.active_buffer().point, 3);
    assert_eq!(ed.echo_msg.as_deref(), Some("Redo!"));
}

#[test]
fn repeated_ctrl_question_mark_redoes_multiple_groups() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("");

    type_keys(&mut ed, "a");
    ed.handle_key(KeyStroke::ctrl('e'));
    type_keys(&mut ed, "b");

    ed.handle_key(KeyStroke::ctrl('/'));
    assert_eq!(ed.active_buffer().text.to_string(), "a");
    ed.handle_key(KeyStroke::ctrl('/'));
    assert_eq!(ed.active_buffer().text.to_string(), "");

    ed.handle_key(KeyStroke::ctrl('?'));
    assert_eq!(ed.active_buffer().text.to_string(), "a");
    assert_eq!(ed.active_buffer().point, 1);
    ed.handle_key(KeyStroke::ctrl('?'));
    assert_eq!(ed.active_buffer().text.to_string(), "ab");
    assert_eq!(ed.active_buffer().point, 2);
}

#[test]
fn ctrl_question_mark_without_redo_history_does_nothing() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("hi");
    ed.handle_key(KeyStroke::ctrl('?'));
    assert_eq!(ed.active_buffer().text.to_string(), "hi");
    assert_eq!(
        ed.echo_msg.as_deref(),
        Some("No further redo information")
    );
}

#[test]
fn redo_survives_motion_after_undo() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("");
    type_keys(&mut ed, "abc");
    ed.handle_key(KeyStroke::ctrl('/'));
    assert_eq!(ed.active_buffer().text.to_string(), "");

    // Moving breaks the undo chain but must not discard redo history.
    ed.handle_key(KeyStroke::ctrl('e'));
    ed.handle_key(KeyStroke::ctrl('?'));
    assert_eq!(ed.active_buffer().text.to_string(), "abc");
    assert_eq!(ed.active_buffer().point, 3);
}

#[test]
fn redo_is_ignored_in_read_only_buffer() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("");
    type_keys(&mut ed, "abc");
    ed.handle_key(KeyStroke::ctrl('/'));
    assert_eq!(ed.active_buffer().text.to_string(), "");
    ed.active_buffer_mut().read_only = true;
    ed.handle_key(KeyStroke::ctrl('?'));
    assert_eq!(ed.active_buffer().text.to_string(), "");
    assert_eq!(ed.echo_msg.as_deref(), Some("Buffer is read-only"));
}

#[test]
fn undo_redo_command_is_named_undo_redo() {
    let spec = cemacs::keymap::command_by_name("undo-redo").unwrap();
    assert_eq!(spec.id, cemacs::keymap::CommandId::Redo);
}

#[test]
fn describe_key_uses_mode_keymap_bindings_without_leaking() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().major_mode = ModeId::Dired;

    // C-h k n: mode keymap resolves dired-next-line.
    ed.handle_key(KeyStroke::ctrl('h'));
    ed.handle_key(KeyStroke::char('k'));
    ed.handle_key(KeyStroke::char('n'));
    let msg = ed.echo_msg.clone().unwrap_or_default();
    assert!(msg.contains("dired-next-line"), "unexpected message: {msg}");

    // The same key is undefined in a non-dired mode.
    ed.active_buffer_mut().major_mode = ModeId::Fundamental;
    ed.handle_key(KeyStroke::ctrl('h'));
    ed.handle_key(KeyStroke::char('k'));
    ed.handle_key(KeyStroke::char('n'));
    let msg = ed.echo_msg.clone().unwrap_or_default();
    assert!(msg.contains("undefined"), "unexpected message: {msg}");
}

#[test]
fn comment_dwim_prompts_for_buffer_comment_prefix_when_mode_has_none() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("line one\n");
    ed.active_buffer_mut().point = 0;

    press_ctrl_x_semicolon(&mut ed);
    let mini = ed.minibuffer.as_ref().expect("comment prefix prompt");
    assert_eq!(mini.mode, cemacs::minibuffer::MinibufferMode::CommentPrefix);

    for c in "//".chars() {
        ed.handle_key(KeyStroke::char(c));
    }
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));

    assert!(ed.minibuffer.is_none());
    assert_eq!(ed.active_buffer().comment_prefix(), Some("//"));
    assert_eq!(ed.active_buffer().text.to_string(), "// line one\n");

    // A second buffer has no override and still prompts.
    let id = ed.alloc_buffer_id();
    let other = cemacs::buffer::Buffer::new(id, "other");
    ed.buffers.push(other);
    ed.switch_active_window_to_buffer(id);
    ed.active_buffer_mut().set_content("other line\n");
    press_ctrl_x_semicolon(&mut ed);
    assert_eq!(
        ed.minibuffer.as_ref().unwrap().mode,
        cemacs::minibuffer::MinibufferMode::CommentPrefix
    );
    ed.handle_key(KeyStroke::ctrl('g'));
}

#[test]
fn set_comment_prefix_command_sets_buffer_local_prefix() {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("");
    ed.execute_command(cemacs::keymap::CommandId::SetCommentPrefix, None);
    assert_eq!(
        ed.minibuffer.as_ref().unwrap().mode,
        cemacs::minibuffer::MinibufferMode::CommentPrefix
    );
    for c in "#".chars() {
        ed.handle_key(KeyStroke::char(c));
    }
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert_eq!(ed.active_buffer().comment_prefix(), Some("#"));
    // Does not comment automatically for the explicit command.
    assert_eq!(ed.active_buffer().text.to_string(), "");
}
