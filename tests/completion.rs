use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::buffer::{Buffer, BufferId};
use cemacs::display::Renderer;
use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};
use cemacs::modes::ModeId;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_completion_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn enter() -> KeyStroke {
    KeyStroke::new(false, false, false, Key::Enter)
}

fn meta_tab() -> KeyStroke {
    KeyStroke::new(false, true, false, Key::Tab)
}

fn ctrl_meta_i() -> KeyStroke {
    KeyStroke::ctrl_meta('i')
}

fn type_keys(ed: &mut Editor, s: &str) {
    for c in s.chars() {
        ed.handle_key(KeyStroke::char(c));
    }
}

fn editor_with(mode: ModeId, content: &str, point: usize) -> Editor {
    let mut ed = Editor::new(100, 30);
    let buf = ed.active_buffer_mut();
    buf.major_mode = mode;
    buf.set_content(content);
    buf.point = point;
    ed
}

#[test]
fn keyword_completion_manual_and_accept_undo() {
    let mut ed = editor_with(ModeId::Rust, "ret", 3);
    ed.handle_key(meta_tab());

    let popup = ed.completion.as_ref().expect("popup should open");
    assert!(popup.candidates.iter().any(|c| c.value == "return"));
    assert!(popup.candidates.iter().all(|c| c.value != "ret"));
    assert!(popup.candidates.iter().any(|c| c.value == "return"));

    // Select `return` if it is not already first.
    while ed
        .completion
        .as_ref()
        .unwrap()
        .selected()
        .map(|c| c.value.as_str())
        != Some("return")
    {
        ed.handle_key(KeyStroke::ctrl('n'));
    }
    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().text.to_string(), "return");
    assert_eq!(ed.active_buffer().point, 6);
    assert!(ed.completion.is_none());

    ed.handle_key(KeyStroke::ctrl('/'));
    assert_eq!(ed.active_buffer().text.to_string(), "ret");
    assert_eq!(ed.active_buffer().point, 3);
}

#[test]
fn keyword_sources_available_for_programming_modes() {
    for (mode, content, expected) in [
        (ModeId::C, "ret", "return"),
        (ModeId::Go, "ret", "return"),
        (ModeId::Java, "ret", "return"),
        (ModeId::Python, "ret", "return"),
        (ModeId::Json, "tru", "true"),
    ] {
        let mut ed = editor_with(mode, content, content.len());
        ed.handle_key(ctrl_meta_i());
        let popup = ed.completion.as_ref().expect("popup should open");
        assert!(
            popup.candidates.iter().any(|c| c.value == expected),
            "mode {mode:?}: {:?}",
            popup.candidates
        );
    }
    let mut ed = editor_with(ModeId::Fundamental, "ret", 3);
    ed.handle_key(meta_tab());
    assert!(ed.completion.is_none());
}

#[test]
fn auto_completion_keyword_and_continue_typing() {
    let mut ed = editor_with(ModeId::Rust, "", 0);
    type_keys(&mut ed, "re");
    assert!(ed.completion.is_some(), "auto popup after two chars");
    assert!(
        ed.completion
            .as_ref()
            .unwrap()
            .candidates
            .iter()
            .any(|c| c.value == "return")
    );
    type_keys(&mut ed, "t");
    let popup = ed.completion.as_ref().expect("popup stays while typing");
    assert!(popup.candidates.iter().any(|c| c.value == "return"));
    assert!(popup.candidates.iter().all(|c| c.value != "re"));
}

#[test]
fn dabbrev_completion_from_current_and_other_buffer() {
    let mut ed = editor_with(ModeId::Fundamental, "foobar\n", 7);
    type_keys(&mut ed, "foo");
    let popup = ed.completion.as_ref().expect("dabbrev auto popup");
    assert!(popup.candidates.iter().any(|c| c.value == "foobar"));

    let mut ed = editor_with(ModeId::Fundamental, "alp", 3);
    let mut other = Buffer::new(BufferId(99), "other");
    other.major_mode = ModeId::Fundamental;
    other.set_content("alpha beta");
    ed.buffers.push(other);
    ed.handle_key(meta_tab());
    let popup = ed.completion.as_ref().expect("dabbrev manual popup");
    assert!(popup.candidates.iter().any(|c| c.value == "alpha"));
}

#[test]
fn file_completion_relative_to_focused_buffer_directory() {
    let dir = temp_dir("files");
    let sub = dir.join("sub");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("nested.txt"), "x").unwrap();
    fs::write(dir.join("main.rs"), "x").unwrap();

    let mut ed = editor_with(ModeId::Rust, "sub/", 4);
    ed.active_buffer_mut().path = Some(dir.join("scratch.rs"));
    ed.handle_key(meta_tab());
    let popup = ed.completion.as_ref().expect("file popup");
    assert!(
        popup
            .candidates
            .iter()
            .any(|c| c.display == "nested.txt" && c.value == "sub/nested.txt"),
        "{:?}",
        popup.candidates
    );

    ed.handle_key(enter());
    assert_eq!(ed.active_buffer().text.to_string(), "sub/nested.txt");
    assert!(ed.completion.is_none());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn accepting_directory_continues_file_completion() {
    let dir = temp_dir("dirs");
    let sub = dir.join("sub");
    fs::create_dir_all(&sub).unwrap();
    fs::write(sub.join("nested.txt"), "x").unwrap();

    let prefix = format!("{}/", dir.display());
    let mut ed = editor_with(ModeId::Rust, &prefix, prefix.len());
    ed.active_buffer_mut().path = Some(dir.join("scratch.rs"));
    ed.handle_key(meta_tab());
    let popup = ed.completion.as_ref().expect("file popup");
    let dir_idx = popup
        .candidates
        .iter()
        .position(|c| c.display == "sub/")
        .expect("sub dir candidate");
    ed.completion.as_mut().unwrap().selected_idx = dir_idx;
    ed.handle_key(enter());

    let text = ed.active_buffer().text.to_string();
    assert!(text.ends_with("sub/"), "{text:?}");
    assert!(ed.completion.is_some(), "popup refreshes inside directory");
    assert!(
        ed.completion
            .as_ref()
            .unwrap()
            .candidates
            .iter()
            .any(|c| c.value.ends_with("sub/nested.txt"))
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn navigation_keys_cycle_and_wrap() {
    let mut ed = editor_with(ModeId::Rust, "re", 2);
    ed.handle_key(meta_tab());
    let popup = ed.completion.as_ref().unwrap();
    let vals: Vec<String> = popup.candidates.iter().map(|c| c.value.clone()).collect();
    assert!(vals.len() >= 2, "{vals:?}");
    assert_eq!(ed.completion.as_ref().unwrap().selected_idx, 0);

    ed.handle_key(KeyStroke::ctrl('n'));
    assert_eq!(ed.completion.as_ref().unwrap().selected_idx, 1);
    ed.handle_key(KeyStroke::new(false, false, false, Key::Tab));
    assert_eq!(ed.completion.as_ref().unwrap().selected_idx, 2 % vals.len());
    ed.handle_key(KeyStroke::ctrl('p'));
    assert_eq!(ed.completion.as_ref().unwrap().selected_idx, 1);
    ed.handle_key(KeyStroke::ctrl('p'));
    assert_eq!(ed.completion.as_ref().unwrap().selected_idx, 0);
    ed.handle_key(KeyStroke::ctrl('p'));
    assert_eq!(ed.completion.as_ref().unwrap().selected_idx, vals.len() - 1);
    ed.handle_key(KeyStroke::new(false, false, false, Key::Tab));
    assert_eq!(ed.completion.as_ref().unwrap().selected_idx, 0);
}

#[test]
fn tab_cycles_and_ret_accepts_selected_candidate() {
    let mut ed = editor_with(ModeId::Rust, "", 0);
    type_keys(&mut ed, "re");
    assert!(ed.completion.is_some());
    let first = ed.completion.as_ref().unwrap().selected().unwrap().value.clone();
    ed.handle_key(KeyStroke::new(false, false, false, Key::Tab));
    let second = ed.completion.as_ref().unwrap().selected().unwrap().value.clone();
    if first == second {
        assert!(ed.completion.as_ref().unwrap().candidates.len() == 1);
    } else {
        ed.handle_key(enter());
        assert_eq!(ed.active_buffer().text.to_string(), second);
        assert_eq!(ed.active_buffer().point, second.len());
    }
}

#[test]
fn ctrl_g_cancels_without_buffer_change() {
    let mut ed = editor_with(ModeId::Rust, "re", 2);
    ed.handle_key(meta_tab());
    assert!(ed.completion.is_some());
    ed.handle_key(KeyStroke::ctrl('g'));
    assert!(ed.completion.is_none());
    assert_eq!(ed.active_buffer().text.to_string(), "re");
    assert_eq!(ed.active_buffer().point, 2);
}

#[test]
fn other_keys_pass_through_and_refresh_or_close_popup() {
    let mut ed = editor_with(ModeId::Rust, "re", 2);
    ed.handle_key(meta_tab());
    assert!(ed.completion.is_some());

    // Tab/C-n/C-p/Ret/C-g are captured; C-b must still move point and then
    // the one-character prefix is too short for the automatic popup.
    ed.handle_key(KeyStroke::ctrl('b'));
    assert_eq!(ed.active_buffer().point, 1);
    assert!(ed.completion.is_none());

    // Typing continues normally through the popup and refreshes it.
    let mut ed = editor_with(ModeId::Rust, "re", 2);
    ed.handle_key(meta_tab());
    ed.handle_key(KeyStroke::char('t'));
    assert_eq!(ed.active_buffer().text.to_string(), "ret");
    assert!(ed.completion.is_some());
}

#[test]
fn popup_closed_when_opening_minibuffer_or_unavailable_modes() {
    let mut ed = editor_with(ModeId::Rust, "re", 2);
    ed.handle_key(meta_tab());
    assert!(ed.completion.is_some());
    ed.handle_key(KeyStroke::meta('x'));
    assert!(ed.minibuffer.is_some());
    assert!(ed.completion.is_none());

    let mut ed = editor_with(ModeId::Rust, "ret", 3);
    ed.active_buffer_mut().read_only = true;
    ed.handle_key(meta_tab());
    assert!(ed.completion.is_none());

    let mut ed = editor_with(ModeId::Dired, "ret", 3);
    ed.handle_key(meta_tab());
    assert!(ed.completion.is_none());
}

#[test]
fn popup_renders_bounded_border_and_selected_row() {
    let mut ed = editor_with(ModeId::Rust, "re", 2);
    ed.show_line_numbers = false;
    ed.handle_key(meta_tab());
    assert!(ed.completion.is_some());

    let mut renderer = Renderer::new(40, 12);
    let frame = renderer.render(&mut ed);
    let mut border = None;
    for y in 0..frame.height {
        for x in 0..frame.width {
            let cell = &frame.cells[y as usize * frame.width as usize + x as usize];
            if cell.ch == '_' && border.is_none() {
                border = Some((x, y));
            }
        }
    }
    let (bx, by) = border.expect("popup border rendered");
    assert!(bx < frame.width && by < frame.height - 1);
    let selected_text = &frame.cells[(by + 1) as usize * frame.width as usize + (bx + 1) as usize];
    assert_eq!(selected_text.bg, ed.theme.region_bg);
    assert_ne!(selected_text.ch, ' ', "text is attached to the border, no padding");
    assert!(by + 3 < frame.height, "popup must not cover echo row");
}

#[test]
fn popup_clamps_near_screen_edges() {
    let content = "re".to_string();
    let mut ed = editor_with(ModeId::Rust, &content, content.len());
    ed.show_line_numbers = false;
    ed.handle_key(meta_tab());
    let mut renderer = Renderer::new(12, 5);
    let frame = renderer.render(&mut ed);
    let mut found = false;
    for y in 0..frame.height {
        for x in 0..frame.width {
            let cell = &frame.cells[y as usize * frame.width as usize + x as usize];
            if cell.ch == '_' {
                found = true;
                assert!(x < frame.width);
                assert!(y < frame.height.saturating_sub(1));
            }
        }
    }
    assert!(found);
}

#[test]
fn auto_completion_does_not_open_inside_existing_word() {
    // Point ends up inside the word `topfn`; RET must insert a newline, not
    // accept a generated dabbrev candidate.
    let mut ed = editor_with(ModeId::Rust, "fn main() {}\n", 0);
    type_keys(&mut ed, "// top");
    assert!(ed.completion.is_none());
    ed.handle_key(enter());
    assert_eq!(
        ed.active_buffer().text.to_string(),
        "// top\nfn main() {}\n"
    );
}

#[test]
fn cancelled_popup_does_not_reopen_on_prefix_key() {
    let mut ed = editor_with(ModeId::Rust, "re", 2);
    ed.handle_key(meta_tab());
    assert!(ed.completion.is_some());
    ed.handle_key(KeyStroke::ctrl('g'));
    assert!(ed.completion.is_none());
    ed.handle_key(KeyStroke::ctrl('x'));
    assert!(ed.completion.is_none());
    ed.handle_key(KeyStroke::ctrl('g'));
    assert!(ed.completion.is_none());
}
