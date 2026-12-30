use cemacs::clipboard::Clipboard;
use cemacs::editor::Editor;
use cemacs::keymap::KeyStroke;

fn memory_editor(content: Option<&str>) -> Editor {
    let mut ed = Editor::new(80, 24);
    ed.clipboard = Clipboard::memory(content);
    ed
}

fn memory_content(ed: &Editor) -> Option<String> {
    match &ed.clipboard {
        Clipboard::Memory(slot) => slot.clone(),
        Clipboard::System(_) => panic!("expected memory clipboard"),
    }
}

#[test]
fn memory_clipboard_copy_and_paste() {
    let mut c = Clipboard::memory(None);
    assert_eq!(c.paste(), None);
    assert!(c.copy("hello"));
    assert_eq!(c.paste().as_deref(), Some("hello"));
}

#[test]
fn kill_region_copies_to_clipboard() {
    let mut ed = memory_editor(None);
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("hello world");
        buf.point = 5;
        buf.set_mark(0);
    }
    ed.handle_key(KeyStroke::ctrl('w'));
    assert_eq!(ed.active_buffer().text.to_string(), " world");
    assert_eq!(memory_content(&ed).as_deref(), Some("hello"));
    assert_eq!(ed.clipboard_last.as_deref(), Some("hello"));
}

#[test]
fn external_clipboard_content_is_pasted_by_yank_and_enters_kill_ring() {
    let mut ed = memory_editor(Some("from-other-app"));
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("abc");
        buf.point = 3;
    }
    ed.handle_key(KeyStroke::ctrl('y'));
    assert_eq!(ed.active_buffer().text.to_string(), "abcfrom-other-app");
    assert_eq!(ed.kill_ring.current(), Some("from-other-app"));
    assert_eq!(ed.clipboard_last.as_deref(), Some("from-other-app"));

    // Second yank does not duplicate the entry (clipboard matches last copy).
    ed.handle_key(KeyStroke::ctrl('y'));
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "abcfrom-other-appfrom-other-app"
    );
    assert_eq!(ed.kill_ring.len(), 1);
}

#[test]
fn internal_kills_do_not_duplicate_and_yank_pop_cycles() {
    let mut ed = memory_editor(None);
    ed.push_kill("first", false, false);
    ed.push_kill("second", false, false);
    assert_eq!(memory_content(&ed).as_deref(), Some("second"));
    assert_eq!(ed.kill_ring.len(), 2);

    {
        let buf = ed.active_buffer_mut();
        buf.set_content("X");
        buf.point = 1;
    }
    ed.handle_key(KeyStroke::ctrl('y'));
    assert_eq!(ed.active_buffer().text.to_string(), "Xsecond");
    assert_eq!(ed.kill_ring.len(), 2);

    ed.handle_key(KeyStroke::meta('y'));
    assert_eq!(ed.active_buffer().text.to_string(), "Xfirst");
}

#[test]
fn empty_clipboard_and_empty_kill_ring_fall_back_cleanly() {
    let mut ed = memory_editor(Some(""));
    ed.active_buffer_mut().set_content("");
    ed.handle_key(KeyStroke::ctrl('y'));
    assert_eq!(ed.echo_msg.as_deref(), Some("Kill ring is empty"));
}
