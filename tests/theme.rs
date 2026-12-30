use cemacs::display::{Color, Renderer};
use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};
use cemacs::modes::ModeId;
use cemacs::theme::{Theme, theme_by_name, theme_names};

fn type_str(ed: &mut Editor, s: &str) {
    for c in s.chars() {
        if c == '\n' {
            ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
        } else {
            ed.handle_key(KeyStroke::char(c));
        }
    }
}

#[test]
fn builtin_themes_have_distinct_colors_and_names() {
    let dark = theme_by_name("modus-vivendi").unwrap();
    let light = theme_by_name("modus-operandi").unwrap();
    assert_eq!(dark, Theme::modus_vivendi());
    assert_eq!(light, Theme::modus_operandi());
    assert_ne!(dark.bg, light.bg);
    assert_ne!(dark.fg, light.fg);
    assert!(theme_by_name("no-such-theme").is_none());

    let names = theme_names();
    assert!(names.contains(&"modus-vivendi"));
    assert!(names.contains(&"modus-operandi"));
    assert!(names.contains(&"gruber-darker"));
    assert_eq!(
        theme_by_name("gruber-darker").unwrap(),
        Theme::gruber_darker()
    );
}

#[test]
fn gruber_darker_isearch_highlights_are_visible_and_distinct() {
    let theme = Theme::gruber_darker();
    assert_ne!(theme.isearch_bg, theme.isearch_current_bg);
    assert_ne!(theme.isearch_bg, theme.bg);
    assert_ne!(theme.isearch_current_bg, theme.bg);
    assert_ne!(theme.isearch_bg, theme.region_bg);
    assert_ne!(theme.isearch_current_bg, theme.region_bg);
    assert_ne!(theme.isearch_fg, theme.isearch_bg);
    assert_ne!(theme.isearch_current_fg, theme.isearch_current_bg);
}

#[test]
fn incremental_search_renders_current_and_other_matches_with_distinct_colors() {
    let mut ed = Editor::new(40, 8);
    ed.show_line_numbers = false;
    ed.active_buffer_mut().set_content("foo foo");
    ed.active_buffer_mut().point = 0;

    ed.handle_key(KeyStroke::ctrl('s'));
    type_str(&mut ed, "foo");
    assert_eq!(ed.active_buffer().point, 3);

    let mut renderer = Renderer::new(40, 8);
    let frame = renderer.render(&mut ed);
    let theme = ed.theme;

    // Current match is the first "foo".
    assert_eq!(frame.cells[0].bg, theme.isearch_current_bg);
    assert_eq!(frame.cells[0].fg, theme.isearch_current_fg);
    assert!(frame.cells[0].bold);

    // Other match is the second "foo".
    assert_eq!(frame.cells[4].bg, theme.isearch_bg);
    assert_eq!(frame.cells[4].fg, theme.isearch_fg);
    assert!(!frame.cells[4].bold);
}

#[test]
fn gruber_darker_cursor_is_yellow() {
    let theme = Theme::gruber_darker();
    assert_eq!(theme.cursor_bg, Color::rgb(0xff, 0xdd, 0x33));
    assert_eq!(theme.cursor_fg, Color::rgb(0x18, 0x18, 0x18));
    assert_ne!(theme.cursor_bg, theme.bg);
    assert_ne!(theme.cursor_fg, theme.cursor_bg);
}

#[test]
fn renderer_draws_cursor_with_theme_cursor_colors_independent_of_char() {
    let mut ed = Editor::new(30, 6);
    ed.show_line_numbers = false;
    {
        let buf = ed.active_buffer_mut();
        buf.set_content("// hi");
        buf.major_mode = ModeId::Rust;
        buf.point = 0;
    }
    let mut renderer = Renderer::new(30, 6);
    let theme = ed.theme;
    let frame = renderer.render(&mut ed);
    // Underlying char is a comment, but cursor keeps the themed colors.
    assert_eq!(frame.cells[0].bg, theme.cursor_bg);
    assert_eq!(frame.cells[0].fg, theme.cursor_fg);

    // Cursor blink/hidden restores the underlying cell colors.
    ed.cursor_visible = false;
    let frame = renderer.render(&mut ed);
    assert_eq!(frame.cells[0].bg, theme.bg);
    assert_ne!(frame.cells[0].fg, theme.cursor_fg);
}

#[test]
fn renderer_picks_up_editor_theme_changes() {
    let mut ed = Editor::new(20, 6);
    ed.show_line_numbers = false;
    ed.active_buffer_mut().set_content("hi");
    ed.active_buffer_mut().point = 1;
    let mut renderer = Renderer::new(20, 6);

    let dark = Theme::gruber_darker();
    let frame = renderer.render(&mut ed);
    assert_eq!(frame.cells[0].bg, dark.bg);
    assert_eq!(frame.cells[0].fg, dark.fg);

    let light = Theme::modus_operandi();
    ed.theme = light;
    let frame = renderer.render(&mut ed);
    assert_eq!(frame.cells[0].bg, light.bg);
    assert_eq!(frame.cells[0].fg, light.fg);
    assert_ne!(frame.cells[0].bg, dark.bg);
}

#[test]
fn load_theme_command_switches_theme_via_fido() {
    let mut ed = Editor::new(100, 30);
    assert_eq!(ed.theme_name, "gruber-darker");

    ed.handle_key(KeyStroke::meta('x'));
    type_str(&mut ed, "load-theme\n");
    // Minibuffer should be open with theme candidates.
    assert_eq!(
        ed.minibuffer.as_ref().unwrap().candidates.len(),
        theme_names().len()
    );
    type_str(&mut ed, "operandi");
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));

    assert_eq!(ed.theme_name, "modus-operandi");
    assert_eq!(ed.theme, Theme::modus_operandi());
    assert_eq!(ed.echo_msg.as_deref(), Some("Loaded theme modus-operandi"));
}

#[test]
fn load_theme_reports_unknown_theme() {
    let mut ed = Editor::new(100, 30);
    ed.handle_key(KeyStroke::meta('x'));
    type_str(&mut ed, "load-theme\n");
    type_str(&mut ed, "nope");
    ed.handle_key(KeyStroke::ctrl('j'));

    assert_eq!(ed.theme_name, "gruber-darker");
    assert_eq!(ed.theme, Theme::gruber_darker());
    assert_eq!(ed.echo_msg.as_deref(), Some("Unknown theme: nope"));
}
