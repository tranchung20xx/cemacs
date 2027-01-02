use cemacs::buffer::{Buffer, BufferId};
use cemacs::editor::Editor;
use cemacs::keymap::{CommandId, Key, KeyStroke};
use cemacs::window::WindowId;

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

fn window_pins(ed: &Editor, id: WindowId) -> (usize, usize) {
    let w = ed.windows.find(id).unwrap();
    let buf = ed.buffers.iter().find(|b| b.id == w.buffer_id).unwrap();
    (buf.pin(w.point_pin), buf.pin(w.top_pin))
}

fn second_window(ed: &Editor) -> WindowId {
    let active = ed.active_window;
    let mut ids = Vec::new();
    ed.windows.collect_ids(&mut ids);
    ids.into_iter().find(|&id| id != active).unwrap()
}

fn enter(ed: &mut Editor) {
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
}

#[test]
fn inactive_window_pins_follow_insert_and_collapse_on_delete() {
    let mut ed = Editor::new(40, 12);
    ed.active_buffer_mut()
        .set_content("aaaa\nbbbb\ncccc\ndddd\n");
    ed.active_buffer_mut().point = 2;
    ed.execute_command(CommandId::SplitWindowBelow, None);
    let inactive_id = second_window(&ed);

    {
        let w = ed.windows.find(inactive_id).unwrap();
        let point_pin = w.point_pin;
        let top_pin = w.top_pin;
        let buf = ed.active_buffer_mut();
        buf.set_pin(point_pin, 7);
        buf.set_pin(top_pin, 4);
    }

    ed.active_buffer_mut().insert(0, "xyz", false);
    assert_eq!(window_pins(&ed, inactive_id), (10, 7));

    // A deletion spanning both inactive positions collapses them to its start.
    ed.active_buffer_mut().delete(5, 12);
    assert_eq!(window_pins(&ed, inactive_id), (5, 5));

    ed.select_window(inactive_id);
    assert_eq!(ed.active_buffer().point, 5);
}

#[test]
fn undo_and_redo_adjust_inactive_window_pins() {
    let mut ed = Editor::new(40, 12);
    ed.active_buffer_mut().set_content("abcdef\n");
    ed.active_buffer_mut().point = 0;
    ed.execute_command(CommandId::SplitWindowBelow, None);
    let inactive_id = second_window(&ed);

    {
        let w = ed.windows.find(inactive_id).unwrap();
        let point_pin = w.point_pin;
        let top_pin = w.top_pin;
        let buf = ed.active_buffer_mut();
        buf.set_pin(point_pin, 4);
        buf.set_pin(top_pin, 2);
    }

    ed.active_buffer_mut().insert(0, "XY", false);
    assert_eq!(window_pins(&ed, inactive_id), (6, 4));

    assert!(ed.active_buffer_mut().undo());
    assert_eq!(window_pins(&ed, inactive_id), (4, 2));

    assert!(ed.active_buffer_mut().redo());
    assert_eq!(window_pins(&ed, inactive_id), (6, 4));
}

#[test]
fn mark_ring_entries_shift_on_insert_and_delete() {
    let mut buf = Buffer::new(BufferId(1), "test");
    buf.set_content("abcdef");
    buf.set_mark(1);
    buf.set_mark(3);
    buf.set_mark(5);
    buf.set_mark(6);
    assert_eq!(buf.mark_ring, vec![1, 3, 5]);

    buf.insert(0, "XY", false);
    assert_eq!(buf.mark_ring, vec![3, 5, 7]);
    assert_eq!(buf.mark, Some(8));

    buf.delete(4, 6);
    assert_eq!(buf.mark_ring, vec![3, 4, 5]);
    assert_eq!(buf.mark, Some(6));
}

#[test]
fn split_creates_independent_window_pins() {
    let mut ed = Editor::new(40, 12);
    ed.active_buffer_mut()
        .set_content("aaaa\nbbbb\ncccc\ndddd\n");
    ed.active_buffer_mut().point = 2;
    ed.execute_command(CommandId::SplitWindowBelow, None);
    let first = ed.active_window;
    let second = second_window(&ed);

    let (first_point_pin, first_top_pin) = {
        let w = ed.windows.find(first).unwrap();
        (w.point_pin, w.top_pin)
    };
    let (second_point_pin, second_top_pin) = {
        let w = ed.windows.find(second).unwrap();
        (w.point_pin, w.top_pin)
    };
    assert_ne!(first_point_pin, second_point_pin);
    assert_ne!(first_top_pin, second_top_pin);
    assert_eq!(ed.active_buffer().pin(second_point_pin), 2);

    ed.active_buffer_mut().point = 12;
    ed.ensure_active_visible();
    ed.select_window(second);
    assert_eq!(ed.active_buffer().point, 2);

    ed.active_buffer_mut().point = 7;
    ed.ensure_active_visible();
    ed.select_window(first);
    assert_eq!(ed.active_buffer().point, 12);
}

#[test]
fn switching_and_killing_buffers_rebinds_window_pins() {
    let mut ed = Editor::new(40, 12);
    ed.active_buffer_mut().set_content("alpha\nbeta\n");
    ed.active_buffer_mut().point = 3;
    let first_id = ed.active_buffer_id();

    let second_id = ed.alloc_buffer_id();
    let mut second = Buffer::new(second_id, "second");
    second.set_content("one\ntwo\nthree\n");
    second.point = 5;
    ed.buffers.push(second);

    ed.execute_command(CommandId::SplitWindowBelow, None);
    let active_window = ed.active_window;
    let other_window = second_window(&ed);

    ed.switch_active_window_to_buffer(second_id);
    assert_eq!(ed.active_buffer_id(), second_id);
    assert_eq!(ed.active_buffer().point, 5);
    {
        let w = ed.windows.find(active_window).unwrap();
        let buf = ed.buffers.iter().find(|b| b.id == second_id).unwrap();
        assert_eq!(buf.pin(w.point_pin), 5);
        assert_eq!(buf.pin(w.top_pin), 0);
    }

    ed.switch_active_window_to_buffer(first_id);
    assert_eq!(ed.active_buffer_id(), first_id);
    assert_eq!(ed.active_buffer().point, 3);

    // Kill the buffer shown only by the active window; it must rebind cleanly.
    ed.switch_active_window_to_buffer(second_id);
    ed.execute_command(CommandId::KillBuffer, None);
    enter(&mut ed);
    assert!(ed.buffers.iter().all(|b| b.name != "second"));
    assert_ne!(ed.active_buffer_id(), second_id);

    ed.ensure_active_visible();
    let w = ed.windows.find(active_window).unwrap();
    let buf = ed.buffers.iter().find(|b| b.id == w.buffer_id).unwrap();
    let _ = buf.pin(w.point_pin);
    let _ = buf.pin(w.top_pin);

    let ow = ed.windows.find(other_window).unwrap();
    assert_eq!(ow.buffer_id, first_id);
    let buf = ed.buffers.iter().find(|b| b.id == first_id).unwrap();
    let _ = buf.pin(ow.point_pin);
    let _ = buf.pin(ow.top_pin);
}
