use cemacs::editor::Editor;
use cemacs::keymap::CommandId;

#[test]
fn windows_showing_same_buffer_keep_independent_saved_points() {
    let mut ed = Editor::new(40, 12);
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("aaaa\nbbbb\ncccc\ndddd\n");
        buf.point = 2;
    }

    ed.execute_command(CommandId::SplitWindowBelow, None);
    // The active window owns Buffer.point; the new window saved the split point.
    assert_eq!(ed.active_buffer().point, 2);

    ed.active_buffer_mut().point = 7; // line 1, col 3 in the active window
    ed.ensure_active_visible();

    ed.execute_command(CommandId::OtherWindow, None);
    assert_eq!(ed.active_buffer().point, 2);

    ed.active_buffer_mut().point = 12; // line 2, col 2
    ed.ensure_active_visible();

    ed.execute_command(CommandId::OtherWindow, None);
    assert_eq!(ed.active_buffer().point, 7);

    ed.execute_command(CommandId::OtherWindow, None);
    assert_eq!(ed.active_buffer().point, 12);
}

#[test]
fn delete_window_restores_remaining_saved_point() {
    let mut ed = Editor::new(40, 12);
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("aaaa\nbbbb\ncccc\ndddd\n");
        buf.point = 2;
    }
    ed.execute_command(CommandId::SplitWindowBelow, None);

    ed.active_buffer_mut().point = 7;
    ed.ensure_active_visible();
    ed.execute_command(CommandId::OtherWindow, None);
    assert_eq!(ed.active_buffer().point, 2);

    ed.active_buffer_mut().point = 12;
    ed.ensure_active_visible();
    ed.execute_command(CommandId::DeleteWindow, None);
    assert_eq!(ed.active_buffer().point, 7);
}
