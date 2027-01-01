use cemacs::buffer::{Buffer, BufferId};
use cemacs::killring::KillRing;

#[test]
fn undo_coalesces_self_inserts_and_reverses_after_break() {
    let mut buf = Buffer::new(BufferId(1), "test");
    for ch in "hello".chars() {
        buf.insert_at_point(&ch.to_string(), true);
    }
    assert_eq!(buf.text.to_string(), "hello");

    // One undo should revert the coalesced "hello".
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "");

    // Breaking the undo chain (e.g. C-g) makes the next undo redo it (GNU Emacs style).
    buf.undo.break_undo_chain();
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "hello");
}

#[test]
fn new_edit_after_undo_discards_redo_branch() {
    let mut buf = Buffer::new(BufferId(1), "test");
    buf.insert_at_point("ab", false);
    assert_eq!(buf.text.to_string(), "ab");
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "");

    buf.insert_at_point("c", false);
    assert_eq!(buf.text.to_string(), "c");
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "");
    // The undone "ab" branch must not be replayed as further undo.
    assert!(!buf.undo());
    assert_eq!(buf.text.to_string(), "");
}

#[test]
fn redo_restores_undone_change_and_point() {
    let mut buf = Buffer::new(BufferId(1), "test");
    buf.insert_at_point("hello", false);
    assert_eq!(buf.text.to_string(), "hello");
    assert_eq!(buf.point, 5);

    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "");
    assert_eq!(buf.point, 0);

    assert!(buf.redo());
    assert_eq!(buf.text.to_string(), "hello");
    assert_eq!(buf.point, 5);
}

#[test]
fn multiple_groups_undo_then_redo_in_original_order() {
    let mut buf = Buffer::new(BufferId(1), "test");
    buf.insert_at_point("a", false);
    buf.undo.push_boundary();
    buf.insert_at_point("b", false);
    assert_eq!(buf.text.to_string(), "ab");

    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "a");
    assert_eq!(buf.point, 1);
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "");
    assert_eq!(buf.point, 0);

    assert!(buf.redo());
    assert_eq!(buf.text.to_string(), "a");
    assert_eq!(buf.point, 1);
    assert!(buf.redo());
    assert_eq!(buf.text.to_string(), "ab");
    assert_eq!(buf.point, 2);
    assert!(!buf.redo());
}

#[test]
fn redo_can_be_undone_and_redone_again() {
    let mut buf = Buffer::new(BufferId(1), "test");
    buf.insert_at_point("a", false);

    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "");
    assert!(buf.redo());
    assert_eq!(buf.text.to_string(), "a");
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "");
    assert!(buf.redo());
    assert_eq!(buf.text.to_string(), "a");
}

#[test]
fn new_edit_clears_redo_history() {
    let mut buf = Buffer::new(BufferId(1), "test");
    buf.insert_at_point("ab", false);
    assert!(buf.undo());
    buf.insert_at_point("c", false);

    assert!(!buf.redo());
    assert_eq!(buf.text.to_string(), "c");
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "");
    assert!(buf.redo());
    assert_eq!(buf.text.to_string(), "c");
}

#[test]
fn redo_replays_multi_operation_group() {
    let mut buf = Buffer::new(BufferId(1), "test");
    buf.insert_at_point("hello", false);
    buf.undo.push_boundary();
    buf.point = 0;
    buf.delete(0, 5);
    buf.insert_at_point("X", false);
    assert_eq!(buf.text.to_string(), "X");

    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "hello");
    assert_eq!(buf.point, 0);
    assert!(buf.redo());
    assert_eq!(buf.text.to_string(), "X");
    assert_eq!(buf.point, 1);
}

#[test]
fn undo_boundary_separates_commands() {
    let mut buf = Buffer::new(BufferId(1), "test");
    buf.insert_at_point("foo", false);
    buf.undo.push_boundary();
    buf.insert_at_point("bar", false);
    assert_eq!(buf.text.to_string(), "foobar");

    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "foo");
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "");
}

#[test]
fn kill_ring_append_prepend_and_pop() {
    let mut kr = KillRing::new(3);
    kr.push("first", false, false);
    kr.push("second", false, false);
    kr.push("-tail", true, false);
    assert_eq!(kr.yank(), Some("second-tail"));

    kr.push("head-", false, true);
    assert_eq!(kr.yank(), Some("head-second-tail"));

    assert_eq!(kr.yank_pop(), Some("first"));
    assert_eq!(kr.yank_pop(), Some("head-second-tail"));
}

#[test]
fn undo_back_to_saved_state_clears_modified_flag() {
    let path = std::env::temp_dir().join(format!(
        "cemacs_modified_test_{}_{}.txt",
        std::process::id(),
        1
    ));
    let _ = std::fs::remove_file(&path);
    let mut buf = Buffer::new(BufferId(7), "test");
    buf.set_content("");
    buf.insert_at_point("a", false);
    buf.undo.push_boundary();
    buf.save_to(&path).unwrap();
    assert!(!buf.modified);

    buf.insert_at_point("b", false);
    buf.undo.push_boundary();
    assert!(buf.modified);

    // Undo back to the saved revision clears `*`.
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "a");
    assert!(!buf.modified);

    // Redo leaves the saved revision again.
    assert!(buf.redo());
    assert_eq!(buf.text.to_string(), "ab");
    assert!(buf.modified);

    // Undoing past the saved revision stays modified.
    assert!(buf.undo());
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "");
    assert!(buf.modified);

    let _ = std::fs::remove_file(&path);
}

#[test]
fn duplicate_consecutive_marks_are_not_pushed_to_mark_ring() {
    let mut buf = Buffer::new(BufferId(8), "test");
    buf.set_content("abcdef");
    buf.set_mark(2);
    buf.set_mark(2);
    buf.set_mark(2);
    assert!(buf.mark_ring.is_empty());
    buf.set_mark(4);
    assert_eq!(buf.mark_ring, vec![2]);
    buf.set_mark(4);
    assert_eq!(buf.mark_ring, vec![2]);
}

#[test]
fn coalescing_cap_finalizes_group_and_starts_a_new_one() {
    let mut buf = Buffer::new(BufferId(1), "test");
    for _ in 0..25 {
        buf.insert_at_point("a", true);
    }
    assert_eq!(buf.text.to_string(), "a".repeat(25));
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "a".repeat(20));
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "");
}

#[test]
fn whitespace_finalizes_the_coalesced_group() {
    let mut buf = Buffer::new(BufferId(1), "test");
    for ch in "ab cd".chars() {
        buf.insert_at_point(&ch.to_string(), true);
    }
    assert_eq!(buf.text.to_string(), "ab cd");
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "ab ");
    assert!(buf.undo());
    assert_eq!(buf.text.to_string(), "");
}
