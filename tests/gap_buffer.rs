use cemacs::buffer::GapBuffer;

#[test]
fn insert_delete_roundtrip_ascii_and_utf8() {
    let mut gb = GapBuffer::new();
    gb.insert(0, "hello world");
    assert_eq!(gb.to_string(), "hello world");
    assert_eq!(gb.len(), 11);

    gb.insert(5, " 🌍 日本語");
    assert_eq!(gb.to_string(), "hello 🌍 日本語 world");

    let removed = gb.delete(5, 5 + " 🌍 日本語".len());
    assert_eq!(removed, " 🌍 日本語");
    assert_eq!(gb.to_string(), "hello world");
}

#[test]
fn line_index_and_line_col_roundtrip() {
    let mut gb = GapBuffer::from_str("first\nsecond line\n日本語\n");
    assert_eq!(gb.line_count(), 4);
    assert_eq!(gb.line_text(0), "first");
    assert_eq!(gb.line_text(1), "second line");
    assert_eq!(gb.line_text(2), "日本語");
    assert_eq!(gb.line_text(3), "");

    let b = gb.line_col_to_byte(2, 2);
    assert_eq!(gb.byte_to_line_col(b), (2, 2));
    assert_eq!(gb.char_at(b), Some('語'));

    // Edit in the middle and verify line cache updates.
    let mid = gb.line_start(1);
    gb.insert(mid, "new1\nnew2\n");
    assert_eq!(gb.line_count(), 6);
    assert_eq!(gb.line_text(1), "new1");
    assert_eq!(gb.line_text(2), "new2");
    assert_eq!(gb.line_text(3), "second line");
    assert_eq!(gb.line_text(4), "日本語");
}

#[test]
fn grow_and_move_gap_many_times() {
    let mut gb = GapBuffer::new();
    for i in 0..200 {
        let s = format!("line {i}\n");
        let pos = if i % 2 == 0 { gb.len() } else { 0 };
        gb.insert(pos, &s);
    }
    assert_eq!(gb.line_count(), 201);
    for l in 0..200 {
        let (s, e) = gb.line_range(l);
        assert!(s <= e);
    }
}
