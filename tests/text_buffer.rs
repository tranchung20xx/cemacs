use cemacs::buffer::TextBuffer;

#[test]
fn insert_delete_roundtrip_ascii_and_utf8() {
    let mut tb = TextBuffer::new();
    tb.insert(0, "hello world");
    assert_eq!(tb.to_string(), "hello world");
    assert_eq!(tb.len_chars(), 11);
    assert_eq!(tb.slice(0, 5), "hello");

    tb.insert(5, " 🌍 日本語");
    assert_eq!(tb.to_string(), "hello 🌍 日本語 world");
    assert_eq!(tb.len_chars(), 17);

    let removed = tb.delete(5, 5 + " 🌍 日本語".chars().count());
    assert_eq!(removed, " 🌍 日本語");
    assert_eq!(tb.to_string(), "hello world");
}

#[test]
fn line_index_and_line_col_roundtrip() {
    let mut tb = TextBuffer::from_str("first\nsecond line\n日本語\n");
    assert_eq!(tb.line_count(), 4);
    assert_eq!(tb.line_text(0), "first");
    assert_eq!(tb.line_text(1), "second line");
    assert_eq!(tb.line_text(2), "日本語");
    assert_eq!(tb.line_text(3), "");

    let b = tb.line_col_to_pos(2, 2);
    assert_eq!(tb.pos_to_line_col(b), (2, 2));
    assert_eq!(tb.char_at(b), Some('語'));

    let mid = tb.line_start(1);
    tb.insert(mid, "new1\nnew2\n");
    assert_eq!(tb.line_count(), 6);
    assert_eq!(tb.line_text(1), "new1");
    assert_eq!(tb.line_text(2), "new2");
    assert_eq!(tb.line_text(3), "second line");
    assert_eq!(tb.line_text(4), "日本語");

    let (s, e) = tb.line_range_with_nl(0);
    assert_eq!(tb.slice(s, e), "first\n");
    let (s, e) = tb.line_range_with_nl(1);
    assert_eq!(tb.slice(s, e), "new1\n");
}

#[test]
fn line_breaks_are_newline_only() {
    let tb = TextBuffer::from_str("a\rb\u{2028}c\nd");
    assert_eq!(tb.line_count(), 2);
    assert_eq!(tb.line_text(0), "a\rb\u{2028}c");
    assert_eq!(tb.line_text(1), "d");
    assert_eq!(tb.line_range(0), (0, 5));
    assert_eq!(tb.line_range_with_nl(0), (0, 6));
}

#[test]
fn byte_offsets_convert_to_char_offsets() {
    let tb = TextBuffer::from_str("aé日z");
    assert_eq!(tb.byte_to_char(0), 0);
    assert_eq!(tb.byte_to_char(1), 1);
    assert_eq!(tb.byte_to_char(3), 2);
    assert_eq!(tb.byte_to_char(6), 3);
    assert_eq!(tb.byte_to_char(7), 4);
    assert_eq!(cemacs::buffer::str_byte_to_char("aé日", 2), 1);
    assert_eq!(cemacs::buffer::str_byte_to_char("aé日", 99), 3);
}

#[test]
fn random_edits_match_string_model() {
    let alphabet: Vec<char> = "abé日\n x".chars().collect();
    let mut tb = TextBuffer::new();
    let mut model = String::new();
    let mut seed = 0x1234_5678u64;
    let mut next = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        (seed >> 33) as usize
    };

    for _ in 0..500 {
        let model_chars = model.chars().count();
        let start = if model_chars == 0 { 0 } else { next() % (model_chars + 1) };
        if next() % 2 == 0 {
            let len = next() % 4;
            let s: String = (0..len).map(|_| alphabet[next() % alphabet.len()]).collect();
            tb.insert(start, &s);
            let byte = model.char_indices().nth(start).map(|(i, _)| i).unwrap_or(model.len());
            model.insert_str(byte, &s);
        } else if start < model_chars {
            let end = (start + 1 + next() % 3).min(model_chars);
            let expected = tb.delete(start, end);
            let bstart = model.char_indices().nth(start).unwrap().0;
            let bend = model.char_indices().nth(end).map(|(i, _)| i).unwrap_or(model.len());
            assert_eq!(expected, &model[bstart..bend]);
            model.replace_range(bstart..bend, "");
        }
        assert_eq!(tb.to_string(), model);
        assert_eq!(tb.len_chars(), model.chars().count());
        let lines = model.matches('\n').count() + 1;
        assert_eq!(tb.line_count(), lines);
        for line in 0..lines {
            let start = tb.line_start(line);
            assert_eq!(tb.pos_to_line(start), line);
            let (s, e) = tb.line_range(line);
            assert_eq!(tb.line_text(line), tb.slice(s, e));
        }
    }
}

#[test]
fn literal_chunk_search_matches_string_model_across_chunks() {
    let mut s = String::new();
    for i in 0..40 {
        s.push_str(&"a".repeat(200 + i * 7));
        s.push_str(if i % 2 == 0 { "needle" } else { "NEEDLE" });
        s.push_str(&"é".repeat(30));
        s.push('\n');
    }
    let tb = TextBuffer::from_str(&s);
    let expected: Vec<(usize, usize)> = s
        .match_indices("needle")
        .map(|(b, m)| {
            (
                s[..b].chars().count(),
                s[..b + m.len()].chars().count(),
            )
        })
        .collect();
    let got = tb.find_literal_matches_from("needle", 0, false).unwrap();
    assert_eq!(got, expected);

    let expected_ci: Vec<(usize, usize)> = {
        let needle = "needle";
        let bytes = s.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i + needle.len() <= bytes.len() {
            if bytes[i..i + needle.len()]
                .iter()
                .zip(needle.as_bytes())
                .all(|(a, b)| a.eq_ignore_ascii_case(b))
            {
                out.push((s[..i].chars().count(), s[..i + needle.len()].chars().count()));
                i += needle.len();
            } else {
                i += 1;
            }
        }
        out
    };
    assert_eq!(
        tb.find_literal_matches_from("needle", 0, true).unwrap(),
        expected_ci
    );
    assert_eq!(
        tb.find_literal_matches_from("é", 0, true),
        None
    );
}

#[test]
fn streaming_save_crlf_chunks_roundtrip() {
    use cemacs::buffer::Buffer;
    use cemacs::buffer::BufferId;
    let dir = std::env::temp_dir().join(format!("cemacs_tb_save_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("crlf.txt");
    let content = "line one 日本\nline two\n".repeat(300);
    let mut buf = Buffer::new(BufferId(1), "crlf.txt");
    buf.eol = cemacs::buffer::Eol::CrLf;
    buf.set_content(&content);
    let written = buf.save_to(&path).unwrap();
    let raw = std::fs::read(&path).unwrap();
    assert_eq!(written, raw.len());
    assert_eq!(raw, content.replace('\n', "\r\n").into_bytes());
    assert_eq!(buf.eol, cemacs::buffer::Eol::CrLf);
    let reopened = Buffer::from_file(BufferId(2), "crlf.txt", &path).unwrap();
    assert_eq!(reopened.text.to_string(), content);
    assert_eq!(reopened.eol, cemacs::buffer::Eol::CrLf);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn buffer_delete_clamps_out_of_range_indices() {
    use cemacs::buffer::{Buffer, BufferId};
    let mut buf = Buffer::new(BufferId(1), "t");
    buf.set_content("abc");
    assert_eq!(buf.delete(5, 10), "");
    assert_eq!(buf.text.to_string(), "abc");
    assert!(!buf.modified);
    assert_eq!(buf.delete(2, 999), "c");
    assert_eq!(buf.text.to_string(), "ab");
    assert_eq!(buf.delete(4, 2), "");
    assert_eq!(buf.text.to_string(), "ab");
    assert_eq!(buf.point, 0);
}

#[test]
fn buffer_from_file_rejects_non_utf8_with_clear_error() {
    use cemacs::buffer::{Buffer, BufferId};
    let path = std::env::temp_dir().join(format!(
        "cemacs_invalid_utf8_{}.txt",
        std::process::id()
    ));
    std::fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
    let err = Buffer::from_file(BufferId(1), "bad.txt", &path).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    let msg = err.to_string();
    assert!(msg.contains("not valid UTF-8"), "unexpected error: {msg}");
    let _ = std::fs::remove_file(&path);
}

#[test]
fn buffer_from_file_preserves_crlf_and_lone_cr() {
    use cemacs::buffer::{Buffer, BufferId};
    let path = std::env::temp_dir().join(format!(
        "cemacs_crlf_lone_cr_{}.txt",
        std::process::id()
    ));
    let raw = b"a\r\nb\r\nc\r";
    std::fs::write(&path, raw).unwrap();
    let mut buf = Buffer::from_file(BufferId(1), "crlf.txt", &path).unwrap();
    assert_eq!(buf.eol, cemacs::buffer::Eol::CrLf);
    assert_eq!(buf.text.to_string(), "a\nb\nc\r");
    buf.set_content("a\nb\nc\r");
    buf.save_to(&path).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), raw);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn buffer_save_to_preserves_manual_major_mode() {
    use cemacs::buffer::{Buffer, BufferId};
    use cemacs::modes::ModeId;
    let dir = std::env::temp_dir().join(format!("cemacs_mode_save_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("notes.txt");
    std::fs::write(&path, "hello\n").unwrap();
    let mut buf = Buffer::from_file(BufferId(1), "notes.txt", &path).unwrap();
    assert_eq!(buf.major_mode, ModeId::Text);
    buf.major_mode = ModeId::Rust;
    buf.insert_at_point("x", false);
    buf.save_to(&path).unwrap();
    assert_eq!(buf.major_mode, ModeId::Rust);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn buffer_revert_clamps_mark_ring_to_new_length() {
    use cemacs::buffer::{Buffer, BufferId};
    let dir = std::env::temp_dir().join(format!("cemacs_revert_ring_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("marks.txt");
    std::fs::write(&path, "abcdef").unwrap();
    let mut buf = Buffer::from_file(BufferId(1), "marks.txt", &path).unwrap();
    buf.set_mark(1);
    buf.set_mark(5);
    assert_eq!(buf.mark_ring, vec![1]);
    std::fs::write(&path, "xy").unwrap();
    buf.revert_from_disk().unwrap();
    assert_eq!(buf.text.to_string(), "xy");
    assert!(buf.mark.is_none_or(|m| m <= 2));
    assert!(buf.mark_ring.iter().all(|&m| m <= 2));
    let _ = std::fs::remove_dir_all(&dir);
}
