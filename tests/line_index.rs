use cemacs::buffer::GapBuffer;

fn ref_line_starts(s: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for (i, b) in s.bytes().enumerate() {
        if b == b'\n' {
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
        s.len()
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
        s.len()
    };
    (start, end)
}

fn ref_byte_to_line(s: &str, starts: &[usize], pos: usize) -> usize {
    let pos = pos.min(s.len());
    match starts.binary_search(&pos) {
        Ok(idx) => idx,
        Err(idx) => idx.saturating_sub(1),
    }
}

fn ref_byte_to_line_col(s: &str, starts: &[usize], pos: usize) -> (usize, usize) {
    let pos = pos.min(s.len());
    let line = ref_byte_to_line(s, starts, pos);
    let start = starts[line];
    (line, s[start..pos].chars().count())
}

fn ref_line_col_to_byte(s: &str, starts: &[usize], line: usize, col: usize) -> usize {
    let (start, end) = ref_line_range(s, starts, line);
    if col == 0 {
        return start;
    }
    for (i, _) in s[start..end].chars().enumerate() {
        if i == col {
            let offset: usize = s[start..end].chars().take(i).map(char::len_utf8).sum();
            return start + offset;
        }
    }
    end
}

fn assert_matches(gb: &GapBuffer, expected: &str) {
    assert_eq!(gb.to_string(), expected);
    assert_eq!(gb.len(), expected.len());
    assert_eq!(gb.is_empty(), expected.is_empty());

    let starts = ref_line_starts(expected);
    let line_count = starts.len();
    assert_eq!(gb.line_count(), line_count, "line_count for {expected:?}");

    for line in 0..line_count {
        let range = ref_line_range(expected, &starts, line);
        assert_eq!(
            gb.line_start(line),
            starts[line],
            "line_start({line}) for {expected:?}"
        );
        assert_eq!(
            gb.line_range(line),
            range,
            "line_range({line}) for {expected:?}"
        );
        assert_eq!(
            gb.line_range_with_nl(line),
            ref_line_range_with_nl(expected, &starts, line),
            "line_range_with_nl({line}) for {expected:?}"
        );
        assert_eq!(
            gb.line_text(line),
            &expected[range.0..range.1],
            "line_text({line}) for {expected:?}"
        );
    }

    // Out-of-range lines clamp to the last line.
    assert_eq!(gb.line_start(line_count + 3), gb.line_start(line_count - 1));
    assert_eq!(gb.line_range(line_count + 3), gb.line_range(line_count - 1));
    assert_eq!(gb.line_text(line_count + 3), gb.line_text(line_count - 1));

    let mut boundaries: Vec<usize> = expected.char_indices().map(|(i, _)| i).collect();
    boundaries.push(expected.len());
    for pos in boundaries {
        assert_eq!(
            gb.byte_to_line(pos),
            ref_byte_to_line(expected, &starts, pos),
            "byte_to_line({pos}) for {expected:?}"
        );
        let (line, col) = gb.byte_to_line_col(pos);
        assert_eq!(
            (line, col),
            ref_byte_to_line_col(expected, &starts, pos),
            "byte_to_line_col({pos}) for {expected:?}"
        );
        assert_eq!(
            gb.line_col_to_byte(line, col),
            pos,
            "line_col_to_byte({line}, {col}) for {expected:?}"
        );
        assert_eq!(
            gb.line_col_to_byte(line, col),
            ref_line_col_to_byte(expected, &starts, line, col)
        );
    }

    // Columns past the end of a line clamp to the line end.
    let last = line_count - 1;
    let (_, end) = ref_line_range(expected, &starts, last);
    assert_eq!(gb.line_col_to_byte(last, 10_000), end);
}

#[test]
fn insert_delete_single_line_start_middle_end() {
    let mut gb = GapBuffer::from_str("hello world");
    let mut expected = "hello world".to_string();

    // Start, middle, end inserts.
    gb.insert(0, "X");
    expected.insert(0, 'X');
    assert_matches(&gb, &expected);

    gb.insert(6, "Y");
    expected.insert(6, 'Y');
    assert_matches(&gb, &expected);

    gb.insert(expected.len(), "Z");
    expected.push('Z');
    assert_matches(&gb, &expected);

    // Start, middle, end deletes.
    assert_eq!(gb.delete(0, 1), "X");
    expected.remove(0);
    assert_matches(&gb, &expected);

    let removed = gb.delete(5, 7);
    expected.drain(5..7);
    assert_eq!(removed, "Y ");
    assert_matches(&gb, &expected);

    let removed = gb.delete(expected.len() - 1, expected.len());
    expected.pop();
    assert_eq!(removed, "Z");
    assert_matches(&gb, &expected);
}

#[test]
fn insert_multiline_with_and_without_trailing_newline() {
    for insert_text in ["a\nb\n", "a\nb", "\n", "\nx\n"] {
        // At line start.
        let mut gb = GapBuffer::from_str("one\ntwo");
        let mut expected = "one\ntwo".to_string();
        gb.insert(0, insert_text);
        expected.insert_str(0, insert_text);
        assert_matches(&gb, &expected);

        // At a line start that is not byte 0.
        let mut gb = GapBuffer::from_str("one\ntwo");
        let mut expected = "one\ntwo".to_string();
        gb.insert(4, insert_text);
        expected.insert_str(4, insert_text);
        assert_matches(&gb, &expected);

        // Inside a line.
        let mut gb = GapBuffer::from_str("one\ntwo");
        let mut expected = "one\ntwo".to_string();
        gb.insert(2, insert_text);
        expected.insert_str(2, insert_text);
        assert_matches(&gb, &expected);

        // At EOF.
        let mut gb = GapBuffer::from_str("one\ntwo");
        let mut expected = "one\ntwo".to_string();
        gb.insert(expected.len(), insert_text);
        expected.push_str(insert_text);
        assert_matches(&gb, &expected);

        // At EOF after a trailing newline.
        let mut gb = GapBuffer::from_str("one\ntwo\n");
        let mut expected = "one\ntwo\n".to_string();
        gb.insert(expected.len(), insert_text);
        expected.push_str(insert_text);
        assert_matches(&gb, &expected);
    }
}

#[test]
fn delete_ranges_with_newlines_and_whole_buffer() {
    let original = "alpha\nbeta\ngamma\ndelta";
    let cases: &[(usize, usize)] = &[
        // Newline at start.
        (5, 6),
        // Newline at end.
        (10, 11),
        // Spanning lines.
        (3, 12),
        // Starting and ending at line boundaries.
        (6, 11),
        // In the middle of lines, including the trailing newline.
        (2, 15),
        // Deleting a whole line's content plus its newline.
        (6, 11),
        // Deleting only the first line's newline at the very start of an edit.
        (0, 6),
        // Delete the rest.
        (0, original.len() - 6),
    ];

    for &(start, end) in cases {
        let mut gb = GapBuffer::from_str(original);
        let mut expected = original.to_string();
        let removed = gb.delete(start, end);
        let expected_removed: String = expected.drain(start..end).collect();
        assert_eq!(removed, expected_removed);
        assert_matches(&gb, &expected);
    }

    // Whole-buffer delete leaves a single empty line.
    let mut gb = GapBuffer::from_str(original);
    let removed = gb.delete(0, gb.len());
    assert_eq!(removed, original);
    assert_matches(&gb, "");
    assert_eq!(gb.line_count(), 1);
    assert_eq!(gb.line_start(0), 0);
    assert_eq!(gb.line_range(0), (0, 0));

    // Whole-buffer delete of text with a trailing newline.
    let mut gb = GapBuffer::from_str("a\nb\n");
    assert_eq!(gb.delete(0, gb.len()), "a\nb\n");
    assert_matches(&gb, "");
}

struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        // Small deterministic LCG (Numerical Recipes constants).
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

fn char_boundaries(s: &str) -> Vec<usize> {
    let mut v: Vec<usize> = s.char_indices().map(|(i, _)| i).collect();
    v.push(s.len());
    v
}

#[test]
fn randomized_insert_delete_matches_string_reference() {
    let mut rng = Lcg(0x1234_5678_9abc_def0);
    let mut gb = GapBuffer::from_str("");
    let mut expected = String::new();
    assert_matches(&gb, &expected);

    for step in 0..1500 {
        if rng.below(100) < 60 {
            let boundaries = char_boundaries(&expected);
            let pos = boundaries[rng.below(boundaries.len())];
            let fragment = FRAGMENTS[rng.below(FRAGMENTS.len())];
            gb.insert(pos, fragment);
            expected.insert_str(pos, fragment);
        } else {
            let boundaries = char_boundaries(&expected);
            let a = rng.below(boundaries.len());
            let b = rng.below(boundaries.len());
            let (lo, hi) = if a <= b {
                (boundaries[a], boundaries[b])
            } else {
                (boundaries[b], boundaries[a])
            };
            let removed = gb.delete(lo, hi);
            let expected_removed: String = expected.drain(lo..hi).collect();
            assert_eq!(removed, expected_removed, "removed mismatch at step {step}");
        }
        assert_matches(&gb, &expected);
    }
}
