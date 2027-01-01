mod common;
use common::type_str;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::dired::{
    apply_wdired_changes, format_mode_bits, format_size, parse_mode_bits, parse_wdired_line,
};
use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};
use cemacs::modes::ModeId;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!("cemacs_dired_{label}_{}_{}", std::process::id(), n));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn dired_line_of(ed: &Editor, name: &str) -> usize {
    ed.active_buffer()
        .dired
        .as_ref()
        .unwrap()
        .entries
        .iter()
        .position(|e| e.name == name)
        .unwrap()
        + cemacs::dired::HEADER_LINES
}

fn point_at_dired_name(ed: &mut Editor, name: &str) {
    let line = dired_line_of(ed, name);
    let buf = ed.active_buffer_mut();
    let (s, e) = buf.text.line_range(line);
    let line_text = buf.text.slice(s, e);
    let col = cemacs::dired::entry_name_col(&line_text)
        .unwrap_or(cemacs::dired::NAME_COL);
    buf.point = (s + col).min(e);
}

#[test]
fn mode_bits_and_line_parsing_roundtrip() {
    let s = format_mode_bits(0o755, false, false);
    assert_eq!(s, "-rwxr-xr-x");
    assert_eq!(parse_mode_bits(&s), Some(0o755));

    let line = "  -rw-r--r--      123 Dec 30 09:00 hello.rs";
    let (perms, name, target) = parse_wdired_line(line).unwrap();
    assert_eq!(perms, "-rw-r--r--");
    assert_eq!(name, "hello.rs");
    assert_eq!(target, None);
    assert_eq!(
        cemacs::dired::entry_name_col(line),
        Some(cemacs::dired::NAME_COL)
    );

    let sym = "  lrwxrwxrwx        6 Dec 30 09:00 link -> target";
    let (perms, name, target) = parse_wdired_line(sym).unwrap();
    assert_eq!(perms, "lrwxrwxrwx");
    assert_eq!(name, "link");
    assert_eq!(target.as_deref(), Some("target"));
}

#[test]
fn human_readable_sizes_and_single_line_header() {
    assert_eq!(format_size(0), "0");
    assert_eq!(format_size(512), "512");
    assert_eq!(format_size(1024), "1.0K");
    assert_eq!(format_size(1536), "1.5K");
    assert_eq!(format_size(12 * 1024), "12K");
    assert_eq!(format_size(2 * 1024 * 1024), "2.0M");

    let dir = temp_dir("header");
    fs::write(dir.join("a.txt"), "hello").unwrap();
    let mut ed = Editor::new(100, 30);
    ed.open_directory(&dir).unwrap();
    let text = ed.active_buffer().text.to_string();
    let first_line = text.lines().next().unwrap();
    assert!(first_line.starts_with("  ") && first_line.ends_with(':'));
    assert!(!first_line.contains("total"));
    // Entry lines start on the second line (one header line only),
    // with "." and ".." always first.
    assert!(text.lines().nth(1).unwrap().ends_with(" ."));
    assert!(text.lines().nth(2).unwrap().ends_with(" .."));
    let file_line = text.lines().nth(3).unwrap();
    assert!(file_line.contains("a.txt"));
    assert_eq!(text.lines().count(), 4);
    assert!(!text.ends_with('\n'));
    assert!(file_line.contains("5"));
    // The old nlink column ("  1 ") is gone.
    assert!(!file_line.contains("   1 "));
    assert_eq!(
        cemacs::dired::entry_name_col(file_line),
        Some(cemacs::dired::NAME_COL)
    );

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dired_open_mark_flag_delete_and_mkdir() {
    let dir = temp_dir("ops");
    fs::write(dir.join("a.txt"), "aaa").unwrap();
    fs::write(dir.join("b.txt"), "bbb").unwrap();
    fs::write(dir.join(".hidden"), "h").unwrap();

    let trash = temp_dir("ops_trash");
    let mut ed = Editor::new(100, 30);
    ed.trash_dir_override = Some(trash.clone());
    ed.open_directory(&dir).unwrap();
    assert_eq!(ed.active_buffer().major_mode, ModeId::Dired);
    assert!(ed.active_buffer().text.to_string().contains(".hidden"));

    // Toggle dotfiles off (`.`)
    ed.handle_key(KeyStroke::char('.'));
    assert!(!ed.active_buffer().text.to_string().contains(".hidden"));

    // Create a directory (`+`)
    ed.handle_key(KeyStroke::char('+'));
    type_str(&mut ed, "subdir\n");
    assert!(dir.join("subdir").is_dir());

    // Flag a.txt for deletion and execute (`x` -> yes)
    point_at_dired_name(&mut ed, "a.txt");
    ed.handle_key(KeyStroke::char('d'));
    assert!(ed.active_buffer().text.to_string().contains("D "));
    ed.handle_key(KeyStroke::char('x'));
    type_str(&mut ed, "yes\n");
    assert!(!dir.join("a.txt").exists());
    assert!(dir.join("b.txt").exists());
    assert!(trash.join("files").join("a.txt").exists());

    let _ = fs::remove_dir_all(&dir);
    let _ = fs::remove_dir_all(&trash);
}

#[test]
fn dired_rename_and_copy() {
    let dir = temp_dir("rencopy");
    fs::write(dir.join("one.txt"), "hello").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_directory(&dir).unwrap();
    point_at_dired_name(&mut ed, "one.txt");

    // Copy one.txt -> two.txt
    ed.handle_key(KeyStroke::char('C'));
    type_str(&mut ed, "two.txt\n");
    assert_eq!(fs::read_to_string(dir.join("two.txt")).unwrap(), "hello");

    // Rename one.txt -> three.txt
    ed.handle_key(KeyStroke::char('R'));
    type_str(&mut ed, "three.txt\n");
    assert!(!dir.join("one.txt").exists());
    assert_eq!(fs::read_to_string(dir.join("three.txt")).unwrap(), "hello");

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn wdired_swap_safe_rename_and_chmod() {
    let dir = temp_dir("wdired_swap");
    let a = dir.join("a.txt");
    let b = dir.join("b.txt");
    fs::write(&a, "content-a").unwrap();
    fs::write(&b, "content-b").unwrap();
    fs::set_permissions(&a, fs::Permissions::from_mode(0o644)).unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_directory(&dir).unwrap();

    // Enter wdired with C-x C-q
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('q'));
    assert_eq!(ed.active_buffer().major_mode, ModeId::Wdired);
    assert!(!ed.active_buffer().read_only);

    // Swap a.txt <-> b.txt and change a's mode to rwxr-xr-x.
    let edited = ed
        .active_buffer()
        .text
        .to_string()
        .replace("-rw-r--r--", "-rwxr-xr-x")
        .replace("a.txt", "__TMP__")
        .replace("b.txt", "a.txt")
        .replace("__TMP__", "b.txt");
    ed.active_buffer_mut().set_content(&edited);

    // Commit with C-c C-c
    ed.handle_key(KeyStroke::ctrl('c'));
    ed.handle_key(KeyStroke::ctrl('c'));

    assert_eq!(ed.active_buffer().major_mode, ModeId::Dired);
    assert_eq!(fs::read_to_string(dir.join("b.txt")).unwrap(), "content-a");
    assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "content-b");
    let mode = fs::metadata(dir.join("b.txt")).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o755);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn wdired_collision_rejected_and_abort_restores() {
    let dir = temp_dir("wdired_err");
    fs::write(dir.join("a.txt"), "1").unwrap();
    fs::write(dir.join("b.txt"), "2").unwrap();

    let state = cemacs::dired::DiredState::new(dir.clone()).unwrap();
    let orig_text = state.render_text();
    let wd = state.snapshot_for_wdired(orig_text.clone());

    let lines: Vec<String> = orig_text
        .replace("b.txt", "a.txt")
        .split('\n')
        .map(String::from)
        .collect();
    let err = apply_wdired_changes(&dir, &wd.snapshot, &lines).unwrap_err();
    assert!(err.contains("already exists"));

    // Abort via editor C-c C-k
    let mut ed = Editor::new(100, 30);
    ed.open_directory(&dir).unwrap();
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('q'));
    ed.active_buffer_mut().insert(0, "garbage", false);
    ed.handle_key(KeyStroke::ctrl('c'));
    ed.handle_key(KeyStroke::ctrl('k'));
    assert_eq!(ed.active_buffer().major_mode, ModeId::Dired);
    assert!(!ed.active_buffer().text.to_string().starts_with("garbage"));
    assert!(dir.join("a.txt").exists() && dir.join("b.txt").exists());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dired_dwim_target_uses_other_dired_window_by_default() {
    let dir_a = temp_dir("dwim_a");
    let dir_b = temp_dir("dwim_b");
    fs::write(dir_a.join("existing.txt"), "x").unwrap();
    fs::write(dir_b.join("b.txt"), "bee").unwrap();
    fs::write(dir_b.join("c.txt"), "see").unwrap();
    let canon_a = fs::canonicalize(&dir_a).unwrap();

    let mut ed = Editor::new(120, 40);
    assert!(ed.dired_dwim_target);

    ed.open_directory(&dir_a).unwrap();
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::char('2'));
    // Open dir_b in the active (first) window; the other window keeps dir_a.
    ed.open_directory(&dir_b).unwrap();
    point_at_dired_name(&mut ed, "b.txt");

    // Copy b.txt: target prompt defaults to the other dired window's dir.
    ed.handle_key(KeyStroke::char('C'));
    let mini = ed.minibuffer.as_ref().unwrap();
    assert_eq!(mini.value(), format!("{}/", canon_a.display()));
    assert_eq!(mini.selected().unwrap().display, ".");
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert!(ed.minibuffer.is_none());
    assert_eq!(fs::read_to_string(dir_a.join("b.txt")).unwrap(), "bee");
    assert!(dir_b.join("b.txt").exists());

    // Move c.txt: same dwim target default.
    ed.handle_key(KeyStroke::char('n'));
    ed.handle_key(KeyStroke::char('R'));
    let mini = ed.minibuffer.as_ref().unwrap();
    assert_eq!(mini.value(), format!("{}/", canon_a.display()));
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert!(!dir_b.join("c.txt").exists());
    assert_eq!(fs::read_to_string(dir_a.join("c.txt")).unwrap(), "see");

    // Toggling off falls back to an empty prompt (current directory base).
    ed.execute_command(cemacs::keymap::CommandId::DiredDwimTarget, None);
    assert!(!ed.dired_dwim_target);
    point_at_dired_name(&mut ed, "b.txt");
    ed.handle_key(KeyStroke::char('C'));
    let mini = ed.minibuffer.as_ref().unwrap();
    assert_eq!(mini.value(), "");
    ed.handle_key(KeyStroke::ctrl('g'));

    let _ = fs::remove_dir_all(&dir_a);
    let _ = fs::remove_dir_all(&dir_b);
}

#[test]
fn dired_auto_revert_updates_external_changes_and_preserves_point() {
    let dir = temp_dir("autorevert");
    fs::write(dir.join("a.txt"), "a").unwrap();
    fs::write(dir.join("b.txt"), "b").unwrap();

    let mut ed = Editor::new(120, 40);
    ed.open_directory(&dir).unwrap();
    point_at_dired_name(&mut ed, "b.txt");
    let (b_line, _) = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line_col(buf.point)
    };
    // Mark b.txt in the dired state; the auto-refresh should preserve marks.
    ed.active_buffer_mut()
        .dired
        .as_mut()
        .unwrap()
        .entries
        .iter_mut()
        .find(|e| e.name == "b.txt")
        .unwrap()
        .mark = cemacs::dired::EntryMark::Marked;

    fs::write(dir.join("c.txt"), "c").unwrap();
    fs::remove_file(dir.join("a.txt")).unwrap();

    assert!(ed.poll_dired_auto_revert());
    let text = ed.active_buffer().text.to_string();
    assert!(text.contains("c.txt"));
    assert!(!text.contains("a.txt"));
    let (new_line, new_col) = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line_col(buf.point)
    };
    assert_eq!(new_line, b_line - 1);
    assert_eq!(new_col, cemacs::dired::NAME_COL);
    let line_text = ed.active_buffer_mut().text.line_text(new_line);
    assert!(line_text.starts_with("* "));
    assert!(line_text.ends_with("b.txt"));

    // Unchanged directory does not refresh again.
    assert!(!ed.poll_dired_auto_revert());

    // Metadata (size) changes are also detected.
    fs::write(dir.join("b.txt"), "b-longer").unwrap();
    assert!(ed.poll_dired_auto_revert());
    assert!(!ed.poll_dired_auto_revert());

    // Wdired editing is skipped by auto-revert.
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('q'));
    assert_eq!(ed.active_buffer().major_mode, ModeId::Wdired);
    fs::write(dir.join("d.txt"), "d").unwrap();
    assert!(!ed.poll_dired_auto_revert());
    assert!(!ed.active_buffer().text.to_string().contains("d.txt"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dired_vertical_motion_snaps_to_filename_column() {
    let dir = temp_dir("navsnap");
    fs::write(dir.join("a.txt"), "a").unwrap();
    fs::write(dir.join("b.txt"), "b").unwrap();

    let mut ed = Editor::new(120, 40);
    ed.open_directory(&dir).unwrap();
    assert_eq!(
        {
            let buf = ed.active_buffer_mut();
            buf.text.pos_to_line_col(buf.point).1
        },
        cemacs::dired::NAME_COL
    );

    // Start on the header line; Down should land on line 1 filename col.
    ed.active_buffer_mut().point = 0;
    ed.handle_key(KeyStroke::new(false, false, false, Key::Down));
    let (line, col) = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line_col(buf.point)
    };
    assert_eq!(line, 1);
    assert_eq!(col, cemacs::dired::NAME_COL);

    // Move horizontally off the filename, then C-n / Up/C-p return to it.
    let line_start = ed.active_buffer_mut().text.line_start(1);
    ed.active_buffer_mut().point = line_start + 3;
    ed.handle_key(KeyStroke::ctrl('n'));
    let (line, col) = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line_col(buf.point)
    };
    assert_eq!(line, 2);
    assert_eq!(col, cemacs::dired::NAME_COL);

    let line_start = ed.active_buffer_mut().text.line_start(2);
    ed.active_buffer_mut().point = line_start + 5;
    ed.handle_key(KeyStroke::new(false, false, false, Key::Up));
    let (line, col) = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line_col(buf.point)
    };
    assert_eq!(line, 1);
    assert_eq!(col, cemacs::dired::NAME_COL);

    ed.active_buffer_mut().point = ed.active_buffer_mut().text.line_start(1) + 2;
    ed.handle_key(KeyStroke::ctrl('p'));
    let (line, col) = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line_col(buf.point)
    };
    assert_eq!(line, 0);
    assert_eq!(col, 0);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dired_dot_entries_open_parent_and_protect_from_destructive_ops() {
    let parent = temp_dir("dot_parent");
    let dir = parent.join("child");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("a.txt"), "a").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_directory(&dir).unwrap();
    {
        let dired = ed.active_buffer().dired.as_ref().unwrap();
        assert_eq!(dired.entries[0].name, ".");
        assert_eq!(dired.entries[1].name, "..");
        assert!(dired.entries[0].is_dir && dired.entries[1].is_dir);
    }

    // RET on "." stays in / refreshes the current directory.
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert_eq!(
        ed.active_buffer().dired.as_ref().unwrap().dir,
        fs::canonicalize(&dir).unwrap()
    );

    // Marking/deleting "." is refused.
    point_at_dired_name(&mut ed, ".");
    ed.handle_key(KeyStroke::char('d'));
    assert_eq!(ed.echo_msg.as_deref(), Some("Cannot mark . or .."));
    let text = ed.active_buffer().text.to_string();
    assert!(!text.contains("D "));

    // RET on ".." opens the parent directory.
    point_at_dired_name(&mut ed, "..");
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert_eq!(
        ed.active_buffer().dired.as_ref().unwrap().dir,
        fs::canonicalize(&parent).unwrap()
    );

    // Wdired rejects editing "." or ".." entries.
    let state = cemacs::dired::DiredState::new(dir.clone()).unwrap();
    let orig = state.render_text();
    let wd = state.snapshot_for_wdired(orig.clone());
    let mut lines: Vec<String> = orig.split('\n').map(String::from).collect();
    let dot_line = cemacs::dired::HEADER_LINES;
    let col = cemacs::dired::entry_name_col(&lines[dot_line]).unwrap();
    let prefix = lines[dot_line][..col].to_string();
    lines[dot_line] = format!("{prefix}renamed");
    let err = apply_wdired_changes(&dir, &wd.snapshot, &lines).unwrap_err();
    assert!(err.contains(". or .."), "unexpected error: {err}");
    assert!(dir.is_dir());

    let _ = fs::remove_dir_all(&parent);
}

#[test]
fn dired_jump_and_point_on_filename() {
    let dir = temp_dir("jump");
    let sub = dir.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let f1 = sub.join("alpha.txt");
    let f2 = sub.join("zeta.txt");
    fs::write(&f1, "a").unwrap();
    fs::write(&f2, "z").unwrap();

    let mut ed = Editor::new(100, 30);
    // Open directory: point starts on filename column (NAME_COL) of first entry.
    ed.open_directory(&sub).unwrap();
    let (_, col) = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line_col(buf.point)
    };
    assert_eq!(col, cemacs::dired::NAME_COL);

    // Moving down with `n` keeps point on filename column.
    ed.handle_key(KeyStroke::char('n'));
    let (_, col2) = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line_col(buf.point)
    };
    assert_eq!(col2, cemacs::dired::NAME_COL);

    // Open zeta.txt, then C-x C-j jumps back to sub/ with point on zeta.txt's name.
    ed.open_file(&f2).unwrap();
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('j'));
    assert_eq!(ed.active_buffer().major_mode, ModeId::Dired);
    let (line, col) = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line_col(buf.point)
    };
    assert_eq!(col, cemacs::dired::NAME_COL);
    let line_str = ed.active_buffer_mut().text.line_text(line);
    assert!(line_str.ends_with("zeta.txt"));

    // C-x C-j from dired jumps to parent dir with point on "sub".
    ed.handle_key(KeyStroke::ctrl('x'));
    ed.handle_key(KeyStroke::ctrl('j'));
    let (line, col) = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line_col(buf.point)
    };
    assert_eq!(col, cemacs::dired::NAME_COL);
    let line_str = ed.active_buffer_mut().text.line_text(line);
    assert!(line_str.ends_with("sub"));

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn wdired_roundtrips_directory_rename() {
    let dir = temp_dir("dir_rename");
    fs::create_dir_all(dir.join("sub")).unwrap();
    let state = cemacs::dired::DiredState::new(dir.clone()).unwrap();
    let orig = state.render_text();
    let wd = state.snapshot_for_wdired(orig.clone());
    let mut lines: Vec<String> = orig.split('\n').map(String::from).collect();
    let sub_line = lines
        .iter()
        .position(|l| l.ends_with(" sub"))
        .expect("directory entry should not have trailing slash");
    let (perms, name, target) = parse_wdired_line(&lines[sub_line]).unwrap();
    assert!(perms.starts_with('d'));
    assert_eq!(name, "sub");
    assert_eq!(target, None);

    let col = cemacs::dired::entry_name_col(&lines[sub_line]).unwrap();
    let prefix = lines[sub_line][..col].to_string();
    lines[sub_line] = format!("{prefix}renamed");
    let summary = apply_wdired_changes(&dir, &wd.snapshot, &lines).unwrap();
    assert_eq!(summary.renamed, 1);
    assert!(dir.join("renamed").is_dir());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn dired_mark_updates_in_place_without_rebuilding_buffer() {
    let dir = temp_dir("inplace_mark");
    fs::write(dir.join("a.txt"), "a").unwrap();
    fs::write(dir.join("b.txt"), "b").unwrap();

    let mut ed = Editor::new(100, 30);
    ed.open_directory(&dir).unwrap();
    let before = ed.active_buffer().text.to_string();
    point_at_dired_name(&mut ed, "a.txt");
    let line = dired_line_of(&ed, "a.txt");
    assert!(ed.active_buffer().text.line_text(line).starts_with(' '));

    ed.handle_key(KeyStroke::char('m'));

    let text = ed.active_buffer().text.to_string();
    assert_eq!(text.len(), before.len());
    let changed: Vec<usize> = before
        .bytes()
        .zip(text.bytes())
        .enumerate()
        .filter_map(|(i, (a, b))| (a != b).then_some(i))
        .collect();
    assert_eq!(changed.len(), 1, "only the mark column changes");
    assert!(ed.active_buffer().text.line_text(line).starts_with("* "));
    assert!(!ed.active_buffer().modified);

    // Point lands at the next entry's filename after marking.
    let next_line = dired_line_of(&ed, "b.txt");
    let pt_line = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line(buf.point)
    };
    assert_eq!(pt_line, next_line);

    // Toggle marks in place (a unmarked, b marked), then unmark all.
    ed.handle_key(KeyStroke::char('t'));
    assert!(ed.active_buffer().text.line_text(line).starts_with(' '));
    assert!(ed.active_buffer().text.line_text(next_line).starts_with('*'));
    ed.handle_key(KeyStroke::char('U'));
    assert!(ed.active_buffer().text.line_text(line).starts_with(' '));
    assert!(ed.active_buffer().text.line_text(next_line).starts_with(' '));
    assert!(!ed.active_buffer().modified);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn mode_bits_preserve_setuid_setgid_sticky() {
    let cases = [
        (0o4755, "-rwsr-xr-x"),
        (0o4644, "-rwSr--r--"),
        (0o2755, "-rwxr-sr-x"),
        (0o2644, "-rw-r-Sr--"),
        (0o1777, "-rwxrwxrwt"),
        (0o1666, "-rw-rw-rwT"),
        (0o6755, "-rwsr-sr-x"),
    ];
    for (mode, text) in cases {
        assert_eq!(format_mode_bits(mode, false, false), text);
        assert_eq!(parse_mode_bits(text), Some(mode));
    }
}

#[cfg(unix)]
#[test]
fn dired_preserves_special_bits_through_unchanged_wdired_commit() {
    let dir = temp_dir("special_bits");
    let file = dir.join("suid.bin");
    fs::write(&file, "x").unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o4755)).unwrap();

    let state = cemacs::dired::DiredState::new(dir.clone()).unwrap();
    let entry = state.entries.iter().find(|e| e.name == "suid.bin").unwrap();
    assert_eq!(entry.mode_bits & 0o7777, 0o4755);
    let orig = state.render_text();
    assert!(orig.contains("-rwsr-xr-x"));
    let wd = state.snapshot_for_wdired(orig.clone());
    let lines: Vec<String> = orig.split('\n').map(String::from).collect();
    let summary = apply_wdired_changes(&dir, &wd.snapshot, &lines).unwrap();
    assert_eq!(summary.chmod_changed, 0);
    let mode = fs::metadata(&file).unwrap().permissions().mode() & 0o7777;
    assert_eq!(mode, 0o4755);

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn dired_opens_symlink_to_directory_as_directory() {
    let dir = temp_dir("symlink_dir");
    let target = dir.join("real");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("child.txt"), "x").unwrap();
    std::os::unix::fs::symlink("real", dir.join("link")).unwrap();

    let state = cemacs::dired::DiredState::new(dir.clone()).unwrap();
    let link = state.entries.iter().find(|e| e.name == "link").unwrap();
    assert!(link.is_symlink);
    assert!(link.is_dir);

    let mut ed = Editor::new(100, 30);
    ed.open_directory(&dir).unwrap();
    point_at_dired_name(&mut ed, "link");
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert_eq!(ed.active_buffer().major_mode, ModeId::Dired);
    assert_eq!(
        ed.active_buffer().dired.as_ref().unwrap().dir,
        fs::canonicalize(&target).unwrap()
    );

    // Removing a symlink-to-directory unlinks only the symlink.
    let link_path = dir.join("link");
    cemacs::dired::remove_entry(&link_path, true).unwrap();
    assert!(fs::symlink_metadata(&link_path).is_err());
    assert!(target.join("child.txt").exists());

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn wdired_rejects_target_that_is_dangling_symlink() {
    let dir = temp_dir("dangling_collision");
    fs::write(dir.join("a.txt"), "a").unwrap();
    std::os::unix::fs::symlink("missing-target", dir.join("b.txt")).unwrap();

    let state = cemacs::dired::DiredState::new(dir.clone()).unwrap();
    let orig = state.render_text();
    let wd = state.snapshot_for_wdired(orig.clone());
    let lines: Vec<String> = orig
        .split('\n')
        .map(|l| {
            if let Some(prefix) = l.strip_suffix(" a.txt") {
                format!("{prefix} b.txt")
            } else {
                l.to_string()
            }
        })
        .collect();
    let err = apply_wdired_changes(&dir, &wd.snapshot, &lines).unwrap_err();
    assert!(err.contains("already exists"), "unexpected error: {err}");
    assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "a");
    assert_eq!(
        fs::read_link(dir.join("b.txt")).unwrap(),
        PathBuf::from("missing-target")
    );

    let _ = fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn wdired_failure_rolls_back_renames_symlinks_and_chmods() {
    use cemacs::dired::{DiredEntry, EntryMark, WdiredSnapshotItem};
    let dir = temp_dir("wdired_rollback_all");
    fs::write(dir.join("a.txt"), "A").unwrap();
    fs::write(dir.join("c.txt"), "C").unwrap();
    fs::set_permissions(dir.join("c.txt"), fs::Permissions::from_mode(0o644)).unwrap();
    std::os::unix::fs::symlink("oldtarget", dir.join("link")).unwrap();

    let state = cemacs::dired::DiredState::new(dir.clone()).unwrap();
    let orig = state.render_text();
    let wd = state.snapshot_for_wdired(orig.clone());
    let mut snapshot = wd.snapshot.clone();
    let mut lines: Vec<String> = orig.split('\n').map(String::from).collect();

    for line in &mut lines {
        if let Some(prefix) = line.strip_suffix(" a.txt") {
            *line = format!("{prefix} b.txt");
        } else if line.ends_with(" c.txt") {
            *line = line.replacen("-rw-r--r--", "-rwxr-xr-x", 1);
        } else if let Some(prefix) = line.strip_suffix("link -> oldtarget") {
            *line = format!("{prefix}link -> newtarget");
        }
    }
    // Add a missing file whose chmod fails after earlier phases succeeded.
    let missing_line = cemacs::dired::format_entry_line(&DiredEntry {
        name: "missing.txt".to_string(),
        is_dir: false,
        is_symlink: false,
        symlink_target: None,
        mode_bits: 0o644,
        size: 0,
        mtime_secs: 0,
        mark: EntryMark::None,
    });
    let missing_line = missing_line.replacen("-rw-r--r--", "-rwxr-xr-x", 1);
    lines.push(missing_line);
    snapshot.push(WdiredSnapshotItem {
        name: "missing.txt".to_string(),
        mode_bits: 0o644,
        symlink_target: None,
        is_symlink: false,
    });

    let err = apply_wdired_changes(&dir, &snapshot, &lines).unwrap_err();
    assert!(err.contains("chmod"), "unexpected error: {err}");
    assert_eq!(fs::read_to_string(dir.join("a.txt")).unwrap(), "A");
    assert!(!dir.join("b.txt").exists());
    assert_eq!(
        fs::read_link(dir.join("link")).unwrap(),
        PathBuf::from("oldtarget")
    );
    let c_mode = fs::metadata(dir.join("c.txt")).unwrap().permissions().mode() & 0o777;
    assert_eq!(c_mode, 0o644);

    let _ = fs::remove_dir_all(&dir);
}
