use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::editor::Editor;
use cemacs::keymap::{
    KeyStroke, command_spec, default_global_keymap, default_mode_keymaps,
};
use cemacs::keys::parse_emacs_key_sequence;
use cemacs::modes::ModeId;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_keymap_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn describe_binding(mode: ModeId, strokes: &[KeyStroke]) -> String {
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().major_mode = mode;
    ed.handle_key(KeyStroke::ctrl('h'));
    ed.handle_key(KeyStroke::char('k'));
    for &stroke in strokes {
        ed.handle_key(stroke);
    }
    ed.echo_msg.clone().unwrap_or_default()
}

#[test]
fn every_global_and_mode_binding_resolves_through_keymap() {
    for (seq, cmd) in default_global_keymap().collect_bindings() {
        let strokes = parse_emacs_key_sequence(&seq)
            .unwrap_or_else(|| panic!("cannot parse global binding {seq}"));
        let spec = command_spec(cmd).unwrap_or_else(|| panic!("missing spec for {seq}"));
        let msg = describe_binding(ModeId::Fundamental, &strokes);
        assert!(
            msg.contains(spec.name),
            "global {seq} did not resolve to {} (got {msg:?})",
            spec.name
        );
    }

    for (mode, map) in default_mode_keymaps() {
        for (seq, cmd) in map.collect_bindings() {
            let strokes = parse_emacs_key_sequence(&seq)
                .unwrap_or_else(|| panic!("cannot parse {mode:?} binding {seq}"));
            let spec =
                command_spec(cmd).unwrap_or_else(|| panic!("missing spec for {mode:?} {seq}"));
            let msg = describe_binding(mode, &strokes);
            assert!(
                msg.contains(spec.name),
                "{mode:?} {seq} did not resolve to {} (got {msg:?})",
                spec.name
            );
        }
    }
}

#[test]
fn ctrl_x_ctrl_j_dired_jump_works_from_file_and_dired() {
    let root = temp_dir("diredjump");
    let dir = root.join("sub");
    fs::create_dir_all(&dir).unwrap();
    let file = dir.join("note.txt");
    fs::write(&file, "hello").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_file(&file).unwrap();

    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('j'));
    assert_eq!(ed.active_buffer().major_mode, ModeId::Dired);
    assert_eq!(
        ed.active_buffer().dired.as_ref().map(|d| d.dir.clone()),
        Some(dir.clone())
    );
    let buf = ed.active_buffer();
    let pt = buf.point;
    assert_eq!(
        buf.text.slice(pt, pt + "note.txt".chars().count()),
        "note.txt"
    );

    // From dired, C-x C-j goes to the parent and puts point on `sub`.
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('j'));
    assert_eq!(ed.active_buffer().major_mode, ModeId::Dired);
    assert_eq!(
        ed.active_buffer().dired.as_ref().map(|d| d.dir.clone()),
        Some(root.clone())
    );
    let buf = ed.active_buffer();
    let pt = buf.point;
    assert_eq!(buf.text.slice(pt, pt + "sub".chars().count()), "sub");

    let _ = fs::remove_dir_all(&root);
}
