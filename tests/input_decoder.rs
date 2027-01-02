use cemacs::input::{KeyDecoder, TerminalEvent};
use cemacs::keymap::{Key, KeyStroke};
use cemacs::keys::KeyRecognizer;

fn keys(events: Vec<TerminalEvent>) -> Vec<KeyStroke> {
    events
        .into_iter()
        .map(|ev| match ev {
            TerminalEvent::Key(ks) => ks,
            TerminalEvent::Resize(..) => panic!("unexpected resize event"),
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

fn decode(bytes: &[u8]) -> Vec<KeyStroke> {
    decode_with(&KeyRecognizer::default(), bytes)
}

fn raw_bytes(ks: KeyStroke) -> Vec<u8> {
    match ks.code {
        Key::Raw { bytes, len } => bytes[..len as usize].to_vec(),
        other => panic!("not a raw key: {other:?}"),
    }
}

#[test]
fn ascii_and_utf8_split_across_chunks() {
    let rec = KeyRecognizer::default();
    let mut dec = KeyDecoder::new();
    dec.feed(b"a\xc3");
    assert_eq!(keys(rec.recognize_all(dec.drain())), vec![KeyStroke::char('a')]);
    assert!(dec.has_pending());
    dec.feed(b"\xa9");
    assert_eq!(keys(rec.recognize_all(dec.drain())), vec![KeyStroke::char('é')]);
    assert!(!dec.has_pending());
}

#[test]
fn control_bytes_map_to_emacs_keys() {
    assert_eq!(
        decode(&[0x01, 0x18, 0x00, 0x09, 0x0d, 0x7f, 0x08, 0x1f]),
        vec![
            KeyStroke::ctrl('a'),
            KeyStroke::ctrl('x'),
            KeyStroke::ctrl(' '),
            KeyStroke::new(false, false, false, Key::Tab),
            KeyStroke::new(false, false, false, Key::Enter),
            KeyStroke::new(false, false, false, Key::Backspace),
            KeyStroke::ctrl('h'),
            KeyStroke::ctrl('_'),
        ]
    );
}

#[test]
fn lone_escape_waits_for_timeout_and_escape_prefix_makes_meta() {
    let rec = KeyRecognizer::default();
    let mut dec = KeyDecoder::new();
    dec.feed(b"\x1b");
    assert!(keys(rec.recognize_all(dec.drain())).is_empty());
    assert!(dec.has_pending());
    assert_eq!(
        keys(rec.recognize_all(dec.flush_timeout())),
        vec![KeyStroke::new(false, false, false, Key::Esc)]
    );

    let mut dec = KeyDecoder::new();
    dec.feed(b"\x1b");
    assert!(keys(rec.recognize_all(dec.drain())).is_empty());
    dec.feed(b"x");
    assert_eq!(
        keys(rec.recognize_all(dec.drain())),
        vec![KeyStroke::meta('x')]
    );
}

#[test]
fn csi_navigation_and_function_keys() {
    assert_eq!(
        decode(b"\x1b[A"),
        vec![KeyStroke::new(false, false, false, Key::Up)]
    );
    assert_eq!(
        decode(b"\x1b[1;5B"),
        vec![KeyStroke::new(true, false, false, Key::Down)]
    );
    assert_eq!(
        decode(b"\x1b[5~"),
        vec![KeyStroke::new(false, false, false, Key::PageUp)]
    );
    assert_eq!(
        decode(b"\x1b[3;2~"),
        vec![KeyStroke::new(false, false, true, Key::Delete)]
    );
    assert_eq!(
        decode(b"\x1bOP"),
        vec![KeyStroke::new(false, false, false, Key::F(1))]
    );
    assert_eq!(
        decode(b"\x1b[15~"),
        vec![KeyStroke::new(false, false, false, Key::F(5))]
    );
    assert_eq!(
        decode(b"\x1b[Z"),
        vec![KeyStroke::new(false, false, true, Key::BackTab)]
    );
}

#[test]
fn kitty_csi_u_and_xterm_modify_other_keys_recognise_ctrl_semicolon() {
    assert_eq!(decode(b"\x1b[59;5u"), vec![KeyStroke::ctrl(';')]);
    assert_eq!(decode(b"\x1b[59;5:1u"), vec![KeyStroke::ctrl(';')]);
    assert_eq!(decode(b"\x1b[44;5u"), vec![KeyStroke::ctrl(',')]);
    assert_eq!(decode(b"\x1b[27;5;59~"), vec![KeyStroke::ctrl(';')]);
    assert_eq!(decode(b"\x1b[120;3u"), vec![KeyStroke::meta('x')]);
    assert_eq!(decode(b"\x1b[27;3;120~"), vec![KeyStroke::meta('x')]);
    assert_eq!(decode(b"\x1b[32;5u"), vec![KeyStroke::ctrl(' ')]);
    assert_eq!(decode(b"\x1b[32;7u"), vec![KeyStroke::ctrl_meta(' ')]);
    assert_eq!(decode(b"\x1b\x00"), vec![KeyStroke::ctrl_meta(' ')]);
}

#[test]
fn shift_modifier_folds_into_shifted_punctuation() {
    // Shift+Comma reported as base ',' (44) with shift only.
    assert_eq!(decode(b"\x1b[44;2u"), vec![KeyStroke::char('<')]);
    // M-< reported as base ',' (44) + Shift+Meta (mods=3 -> param 4).
    assert_eq!(decode(b"\x1b[44;4u"), vec![KeyStroke::meta('<')]);
    // M-< reported as already-shifted '<' (60) + Shift+Meta.
    assert_eq!(decode(b"\x1b[60;4u"), vec![KeyStroke::meta('<')]);
    // M-> via modifyOtherKeys base '.' (46) and via already-shifted '>'.
    assert_eq!(decode(b"\x1b[46;4u"), vec![KeyStroke::meta('>')]);
    assert_eq!(decode(b"\x1b[27;4;46~"), vec![KeyStroke::meta('>')]);
    assert_eq!(decode(b"\x1b[62;4u"), vec![KeyStroke::meta('>')]);
    // Legacy ESC '<' / ESC '>'.
    assert_eq!(decode(b"\x1b<"), vec![KeyStroke::meta('<')]);
    assert_eq!(decode(b"\x1b>"), vec![KeyStroke::meta('>')]);
}

#[test]
fn unknown_sequences_become_raw_keys_without_dropping_bytes() {
    let seq = b"\x1b[999z";
    let out = decode(seq);
    assert_eq!(out.len(), 1);
    assert_eq!(raw_bytes(out[0]), seq.to_vec());

    // Incomplete CSI is flushed as raw bytes on timeout.
    let rec = KeyRecognizer::default();
    let mut dec = KeyDecoder::new();
    dec.feed(b"\x1b[1;5");
    assert!(dec.drain().is_empty());
    let flushed = keys(rec.recognize_all(dec.flush_timeout()));
    assert_eq!(flushed.len(), 1);
    assert_eq!(raw_bytes(flushed[0]), b"\x1b[1;5".to_vec());
}

#[test]
fn long_unknown_sequences_are_chunked_into_multiple_raw_keys() {
    let mut seq = b"\x1b[".to_vec();
    seq.extend_from_slice(b"1;1;1;1;1;1;1;1;1z");
    assert!(seq.len() > 16);
    let out = decode(&seq);
    assert_eq!(out.len(), 2);
    let mut joined = Vec::new();
    for ks in out {
        joined.extend(raw_bytes(ks));
    }
    assert_eq!(joined, seq);
}

#[test]
fn incomplete_utf8_is_preserved_when_flushed_on_timeout() {
    let rec = KeyRecognizer::default();
    let mut dec = KeyDecoder::new();
    dec.feed(b"a\xc3");
    assert_eq!(keys(rec.recognize_all(dec.drain())), vec![KeyStroke::char('a')]);
    assert!(dec.has_pending());
    let flushed = keys(rec.recognize_all(dec.flush_timeout()));
    assert_eq!(flushed.len(), 1);
    assert_eq!(raw_bytes(flushed[0]), vec![0xc3]);
    assert!(!dec.has_pending());

    // ESC followed by an incomplete UTF-8 sequence is flushed byte-for-byte
    // rather than dropping the trailing lead byte.
    let mut dec = KeyDecoder::new();
    dec.feed(b"\x1b\xc3");
    assert!(dec.drain().is_empty());
    let flushed = keys(rec.recognize_all(dec.flush_timeout()));
    assert_eq!(flushed.len(), 1);
    assert_eq!(raw_bytes(flushed[0]), vec![0x1b, 0xc3]);
}
