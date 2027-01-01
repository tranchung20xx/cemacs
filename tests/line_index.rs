use cemacs::buffer::TextBuffer;

fn byte_idx(s: &str, char_pos: usize) -> usize {
    s.char_indices()
        .nth(char_pos)
        .map(|(i, _)| i)
        .unwrap_or(s.len())
}

fn ref_line_starts(s: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for (i, ch) in s.chars().enumerate() {
        if ch == '\n' {
            starts.push(i + 1);
        }
    }
    starts
}

fn ref_line_range(s: &str, starts: &[usize], line: usize) -> (usize, usize) {
    let last = starts.len() - 1;
    let line = line.min(last);
    let start = starts[line];
    let end = if line < last {
        starts[line + 1] - 1
    } else {
        s.chars().count()
    };
    (start, end)
}

fn ref_line_range_with_nl(s: &str, starts: &[usize], line: usize) -> (usize, usize) {
    let last = starts.len() - 1;
    let line = line.min(last);
    let start = starts[line];
    let end = if line < last {
        starts[line + 1]
    } else {
        s.chars().count()
    };
    (start, end)
}

fn ref_pos_to_line(s: &str, starts: &[usize], pos: usize) -> usize {
    let pos = pos.min(s.chars().count());
    match starts.binary_search(&pos) {
        Ok(idx) => idx,
        Err(idx) => idx.saturating_sub(1),
    }
}

fn ref_pos_to_line_col(s: &str, starts: &[usize], pos: usize) -> (usize, usize) {
    let pos = pos.min(s.chars().count());
    let line = ref_pos_to_line(s, starts, pos);
    let start = starts[line];
    (line, pos - start)
}

fn slice_chars(s: &str, start: usize, end: usize) -> String {
    s.chars().skip(start).take(end.saturating_sub(start)).collect()
}

fn assert_matches(tb: &TextBuffer, expected: &str) {
    assert_eq!(tb.to_string(), expected);
    assert_eq!(tb.len_chars(), expected.chars().count());
    assert_eq!(tb.is_empty(), expected.is_empty());

    let starts = ref_line_starts(expected);
    let line_count = starts.len();
    assert_eq!(tb.line_count(), line_count, "line_count for {expected:?}");

    for line in 0..line_count {
        let range = ref_line_range(expected, &starts, line);
        assert_eq!(
            tb.line_start(line),
            starts[line],
            "line_start({line}) for {expected:?}"
        );
        assert_eq!(
            tb.line_range(line),
            range,
            "line_range({line}) for {expected:?}"
        );
        assert_eq!(
            tb.line_range_with_nl(line),
            ref_line_range_with_nl(expected, &starts, line),
            "line_range_with_nl({line}) for {expected:?}"
        );
        assert_eq!(
            tb.line_text(line),
            slice_chars(expected, range.0, range.1),
            "line_text({line}) for {expected:?}"
        );
    }

    // Out-of-range lines clamp to the last line.
    assert_eq!(tb.line_start(line_count + 3), tb.line_start(line_count - 1));
    assert_eq!(tb.line_range(line_count + 3), tb.line_range(line_count - 1));
    assert_eq!(tb.line_text(line_count + 3), tb.line_text(line_count - 1));

    let char_len = expected.chars().count();
    for pos in 0..=char_len {
        assert_eq!(
            tb.pos_to_line(pos),
            ref_pos_to_line(expected, &starts, pos),
            "pos_to_line({pos}) for {expected:?}"
        );
        let (line, col) = tb.pos_to_line_col(pos);
        assert_eq!(
            (line, col),
            ref_pos_to_line_col(expected, &starts, pos),
            "pos_to_line_col({pos}) for {expected:?}"
        );
        assert_eq!(tb.line_col_to_pos(line, col), pos);
    }

    // Columns past the end of a line clamp to the line end.
    let last = line_count - 1;
    let (_, end) = ref_line_range(expected, &starts, last);
    assert_eq!(tb.line_col_to_pos(last, 10_000), end);
}

#[test]
fn insert_delete_single_line_start_middle_end() {
    let mut tb = TextBuffer::from_str("hello world");
    let mut expected = "hello world".to_string();

    tb.insert(0, "X");
    expected.insert(0, 'X');
    assert_matches(&tb, &expected);

    tb.insert(6, "Y");
    expected.insert(6, 'Y');
    assert_matches(&tb, &expected);

    tb.insert(expected.chars().count(), "Z");
    expected.push('Z');
    assert_matches(&tb, &expected);

    assert_eq!(tb.delete(0, 1), "X");
    expected.remove(0);
    assert_matches(&tb, &expected);

    let removed = tb.delete(5, 7);
    expected.drain(5..7);
    assert_eq!(removed, "Y ");
    assert_matches(&tb, &expected);

    let end = expected.chars().count();
    let removed = tb.delete(end - 1, end);
    expected.pop();
    assert_eq!(removed, "Z");
    assert_matches(&tb, &expected);
}

#[test]
fn insert_multiline_with_and_without_trailing_newline() {
    for insert_text in ["a\nb\n", "a\nb", "\n", "\nx\n"] {
        for pos in [0, 4, 2, 7] {
            let mut tb = TextBuffer::from_str("one\ntwo");
            let mut expected = "one\ntwo".to_string();
            let byte = byte_idx(&expected, pos);
            tb.insert(pos, insert_text);
            expected.insert_str(byte, insert_text);
            assert_matches(&tb, &expected);
        }

        let mut tb = TextBuffer::from_str("one\ntwo\n");
        let mut expected = "one\ntwo\n".to_string();
        let pos = expected.chars().count();
        tb.insert(pos, insert_text);
        expected.push_str(insert_text);
        assert_matches(&tb, &expected);
    }
}

#[test]
fn delete_ranges_with_newlines_and_whole_buffer() {
    let original = "alpha\nbeta\ngamma\ndelta";
    let cases: &[(usize, usize)] = &[
        (5, 6),
        (10, 11),
        (3, 12),
        (6, 11),
        (2, 15),
        (6, 11),
        (0, 6),
        (0, original.chars().count() - 6),
    ];

    for &(start, end) in cases {
        let mut tb = TextBuffer::from_str(original);
        let mut expected_chars: Vec<char> = original.chars().collect();
        let removed = tb.delete(start, end);
        let expected_removed: String = expected_chars.drain(start..end).collect();
        assert_eq!(removed, expected_removed);
        let expected: String = expected_chars.iter().collect();
        assert_matches(&tb, &expected);
    }

    let mut tb = TextBuffer::from_str(original);
    let removed = tb.delete(0, tb.len_chars());
    assert_eq!(removed, original);
    assert_matches(&tb, "");
    assert_eq!(tb.line_count(), 1);
    assert_eq!(tb.line_start(0), 0);
    assert_eq!(tb.line_range(0), (0, 0));

    let mut tb = TextBuffer::from_str("a\nb\n");
    assert_eq!(tb.delete(0, tb.len_chars()), "a\nb\n");
    assert_matches(&tb, "");
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 16
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() as usize) % n
    }
}

const FRAGMENTS: &[&str] = &[
    "a", "b", " ", "\n", "\n", "é", "日本", "🌍", "xy", "z\nq\n", "é\n日",
];

#[test]
fn randomized_insert_delete_matches_string_reference() {
    let mut rng = Lcg(0x1234_5678_9abc_def0);
    let mut tb = TextBuffer::from_str("");
    let mut expected: Vec<char> = Vec::new();
    assert_matches(&tb, "");

    for step in 0..1500 {
        let len = expected.len();
        if rng.below(100) < 60 {
            let pos = rng.below(len + 1);
            let fragment = FRAGMENTS[rng.below(FRAGMENTS.len())];
            tb.insert(pos, fragment);
            let tail: Vec<char> = expected.split_off(pos);
            expected.extend(fragment.chars());
            expected.extend(tail);
        } else {
            let a = rng.below(len + 1);
            let b = rng.below(len + 1);
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            let removed = tb.delete(lo, hi);
            let expected_removed: String = expected.drain(lo..hi).collect();
            assert_eq!(removed, expected_removed, "removed mismatch at step {step}");
        }
        let expected_str: String = expected.iter().collect();
        assert_matches(&tb, &expected_str);
    }
}
