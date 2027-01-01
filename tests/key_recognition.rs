use std::ffi::OsStr;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::config::{
    cache_dir, config_dir, config_dir_from, data_dir, keys_config_path, snippets_file_path,
    state_dir,
};
use cemacs::minibuffer::history_file_path;
use cemacs::editor::Editor;
use cemacs::input::{KeyDecoder, TerminalEvent};
use cemacs::keymap::{Key, KeyStroke};
use cemacs::keys::{KeyRecognizer, parse_emacs_key_sequence};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_keys_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn keys(events: Vec<TerminalEvent>) -> Vec<KeyStroke> {
    events
        .into_iter()
        .map(|ev| match ev {
            TerminalEvent::Key(ks) => ks,
            TerminalEvent::Resize(..) => panic!("unexpected resize"),
        })
        .collect()
}

fn decode_with(rec: &KeyRecognizer, bytes: &[u8]) -> Vec<KeyStroke> {
    let mut dec = KeyDecoder::new();
    dec.feed(bytes);
    let mut out = keys(rec.recognize_all(dec.drain()));
    if dec.has_pending() {
        out.extend(keys(rec.recognize_all(dec.flush_timeout())));
    }
    out
}

#[test]
fn kitty_alternate_keys_resolve_shifted_character() {
    let rec = KeyRecognizer::default();
    // primary ',', shifted '<', base-layout ',', Shift+Meta (param 4)
    assert_eq!(
        decode_with(&rec, b"\x1b[44:60:44;4u"),
        vec![KeyStroke::meta('<')]
    );
    // primary 'y', shifted 'Y', base 'z', Shift only (param 2)
    assert_eq!(
        decode_with(&rec, b"\x1b[121:89:122;2u"),
        vec![KeyStroke::char('Y')]
    );
    // Already-shifted codepoint with shift still yields the shifted char.
    assert_eq!(
        decode_with(&rec, b"\x1b[60;4u"),
        vec![KeyStroke::meta('<')]
    );
}

#[test]
fn ctrl_question_mark_decodes_from_kitty_modify_other_keys_and_config() {
    let rec = KeyRecognizer::default();
    assert_eq!(decode_with(&rec, b"\x1b[63;5u"), vec![KeyStroke::ctrl('?')]);
    assert_eq!(decode_with(&rec, b"\x1b[63;6u"), vec![KeyStroke::ctrl('?')]);
    assert_eq!(
        decode_with(&rec, b"\x1b[27;5;63~"),
        vec![KeyStroke::ctrl('?')]
    );

    // Legacy terminals send 0x7f for both DEL/Backspace and C-?; provide a
    // config workaround without changing the default Backspace behavior.
    let legacy = KeyRecognizer::with_config_str(
        "decode \"\\x7f\" C-?\ndecode \"\\x08\" <backspace>\n",
    );
    assert_eq!(decode_with(&legacy, b"\x7f"), vec![KeyStroke::ctrl('?')]);
    assert_eq!(
        decode_with(&legacy, b"\x08"),
        vec![KeyStroke::new(false, false, false, Key::Backspace)]
    );
    assert_eq!(
        parse_emacs_key_sequence("C-?").unwrap(),
        vec![KeyStroke::ctrl('?')]
    );
}

#[test]
fn layout_fallback_and_custom_layout_config() {
    let rec = KeyRecognizer::default();
    assert_eq!(
        decode_with(&rec, b"\x1b[46;4u"),
        vec![KeyStroke::meta('>')]
    );

    // Custom layout: base 'y' + Shift -> '@'.
    let custom = KeyRecognizer::with_config_str("layout y @\n");
    assert_eq!(
        decode_with(&custom, b"\x1b[121;2u"),
        vec![KeyStroke::char('@')]
    );
    // Quoted tokens work too.
    let custom = KeyRecognizer::with_config_str("layout \",\" \"_\"\n");
    assert_eq!(
        decode_with(&custom, b"\x1b[44;2u"),
        vec![KeyStroke::char('_')]
    );
}

#[test]
fn decode_map_remaps_wire_bytes_and_expands_sequences() {
    let config = r#"
        # legacy terminal: ESC , should be M-<
        decode "\e," M-<
        # function key expands to a multi-key sequence
        decode "\e[1;5P" C-x C-f
        malformed line with no quote
        decode "\e[999z" NotAValidToken!!
    "#;
    let rec = KeyRecognizer::with_config_str(config);

    assert_eq!(decode_with(&rec, b"\x1b,"), vec![KeyStroke::meta('<')]);
    assert_eq!(
        decode_with(&rec, b"\x1b[1;5P"),
        vec![KeyStroke::ctrl('x'), KeyStroke::ctrl('f')]
    );

    // Unmatched unknown sequence still passes through as raw chunks.
    let unknown = decode_with(&rec, b"\x1b[999x");
    assert_eq!(unknown.len(), 1);
    assert!(matches!(unknown[0].code, Key::Raw { .. }));
}

#[test]
fn decode_map_can_remap_known_sequences_by_raw_bytes() {
    // Override CSI Up to insert the letter k.
    let rec = KeyRecognizer::with_config_str("decode \"\\x1b[A\" k\n");
    assert_eq!(decode_with(&rec, b"\x1b[A"), vec![KeyStroke::char('k')]);
}

#[test]
fn key_sequence_notation_parser() {
    assert_eq!(
        parse_emacs_key_sequence("C-x C-;").unwrap(),
        vec![KeyStroke::ctrl('x'), KeyStroke::ctrl(';')]
    );
    assert_eq!(
        parse_emacs_key_sequence("M-<").unwrap(),
        vec![KeyStroke::meta('<')]
    );
    assert_eq!(
        parse_emacs_key_sequence("C-M-SPC").unwrap(),
        vec![KeyStroke::ctrl_meta(' ')]
    );
    assert_eq!(
        parse_emacs_key_sequence("M-C-SPC").unwrap(),
        vec![KeyStroke::ctrl_meta(' ')]
    );
    assert_eq!(
        parse_emacs_key_sequence("C-<f1>").unwrap(),
        vec![KeyStroke::new(true, false, false, Key::F(1))]
    );
    assert_eq!(
        parse_emacs_key_sequence("C-<up>").unwrap(),
        vec![KeyStroke::new(true, false, false, Key::Up)]
    );
    assert_eq!(
        parse_emacs_key_sequence("SPC RET TAB DEL").unwrap(),
        vec![
            KeyStroke::char(' '),
            KeyStroke::new(false, false, false, Key::Enter),
            KeyStroke::new(false, false, false, Key::Tab),
            KeyStroke::new(false, false, false, Key::Backspace),
        ]
    );
    assert!(parse_emacs_key_sequence("not-a-key!!").is_none());
    assert_eq!(
        parse_emacs_key_sequence(r#"C-> C-< C-" C-: C-c l C-c C-< M-^"#).unwrap(),
        vec![
            KeyStroke::ctrl('>'),
            KeyStroke::ctrl('<'),
            KeyStroke::ctrl('"'),
            KeyStroke::ctrl(':'),
            KeyStroke::ctrl('c'),
            KeyStroke::char('l'),
            KeyStroke::ctrl('c'),
            KeyStroke::ctrl('<'),
            KeyStroke::meta('^'),
        ]
    );
}

#[test]
fn ctrl_shift_symbol_keys_decode_to_multiple_cursor_chords() {
    let rec = KeyRecognizer::default();
    assert_eq!(decode_with(&rec, b"\x1b[46:62;6u"), vec![KeyStroke::ctrl('>')]);
    assert_eq!(decode_with(&rec, b"\x1b[44:60;6u"), vec![KeyStroke::ctrl('<')]);
    assert_eq!(decode_with(&rec, b"\x1b[39:34;6u"), vec![KeyStroke::ctrl('"')]);
    assert_eq!(decode_with(&rec, b"\x1b[59:58;6u"), vec![KeyStroke::ctrl(':')]);
}

#[test]
fn config_file_loads_rules() {
    let dir = temp_dir("configfile");
    let path = dir.join("keys.conf");
    fs::write(&path, "decode \"\\e,\" M-<\nlayout \",\" \"_\"\n").unwrap();
    let rec = KeyRecognizer::from_config_file(&path);
    assert_eq!(decode_with(&rec, b"\x1b,"), vec![KeyStroke::meta('<')]);
    assert_eq!(
        decode_with(&rec, b"\x1b[44;2u"),
        vec![KeyStroke::char('_')]
    );
    // Missing file falls back to defaults.
    let missing = KeyRecognizer::from_config_file(&dir.join("nope.conf"));
    assert_eq!(
        decode_with(&missing, b"\x1b[44;2u"),
        vec![KeyStroke::char('<')]
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn config_path_resolution() {
    let dir = config_dir_from(Some(OsStr::new("/tmp/xdg")), None, None).unwrap();
    assert_eq!(dir, PathBuf::from("/tmp/xdg/cemacs"));
    let dir = config_dir_from(None, Some(OsStr::new("/home/u")), None).unwrap();
    assert_eq!(dir, PathBuf::from("/home/u/.config/cemacs"));
    assert!(config_dir_from(None, None, None).is_none());
    // keys_config_path is derived from the same config directory.
    if let Some(path) = keys_config_path() {
        assert_eq!(path.file_name().unwrap(), "keys.conf");
    }
}

#[test]
fn recognized_keys_drive_editor_commands() {
    let rec = KeyRecognizer::with_config_str("decode \"\\e,\" M-<\n");
    let mut ed = Editor::new(80, 24);
    ed.active_buffer_mut().set_content("abc\ndef\n");
    ed.active_buffer_mut().point = 3;

    for ks in decode_with(&rec, b"\x1b,") {
        ed.handle_key(ks);
    }
    assert_eq!(ed.active_buffer().point, 0);

    for ks in decode_with(&rec, b"\x1b>") {
        ed.handle_key(ks);
    }
    assert_eq!(ed.active_buffer().point, 8);
}


#[test]
fn directories_runtime_paths_are_under_project_name() {
    let config = config_dir().expect("config dir");
    assert!(config.is_absolute());
    for dir in [
        config.clone(),
        cache_dir().expect("cache dir"),
        state_dir().expect("state dir"),
        data_dir().expect("data dir"),
    ] {
        assert!(dir.is_absolute(), "{dir:?}");
        assert!(
            dir.components()
                .any(|c| c.as_os_str() == std::ffi::OsStr::new("cemacs")),
            "{dir:?} should contain cemacs"
        );
    }
    assert!(history_file_path().unwrap().starts_with(&config));
    assert!(keys_config_path().unwrap().starts_with(&config));
    assert!(snippets_file_path().unwrap().starts_with(&config));
}
