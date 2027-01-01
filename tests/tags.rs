use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

use cemacs::completion::{candidates_for, context_at};
use cemacs::editor::Editor;
use cemacs::keymap::{CommandId, Key, KeyStroke};
use cemacs::tags::{TagLocation, TagTable};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "cemacs_tags_{label}_{}_{}",
        std::process::id(),
        n
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn parses_emacs_tags_and_standard_ctags() {
    let dir = temp_dir("parse");
    fs::write(dir.join("a.rs"), "fn foo() {}\nfn bar() {}\n").unwrap();
    let tags_path = dir.join("TAGS");
    let content = "\x0c\na.rs,24\nfn foo() {}\x7ffoo\x011,0\nfn bar() {}\x7fbar\x012,12\n";
    fs::write(&tags_path, content).unwrap();
    let table = TagTable::load(&tags_path).unwrap();
    assert_eq!(table.len(), 2);
    let foo = table.exact("foo");
    assert_eq!(foo.len(), 1);
    assert_eq!(foo[0].file, dir.join("a.rs"));
    assert_eq!(foo[0].resolve_line(), 0);
    assert_eq!(table.exact("bar")[0].resolve_line(), 1);
    assert_eq!(table.names_with_prefix("f", 10), vec!["foo"]);
    assert_eq!(table.names_with_prefix("", 10), vec!["bar", "foo"]);

    let ctags_path = dir.join("tags");
    fs::write(
        &ctags_path,
        "foo\ta.rs\t/^fn foo() {}$/;\"\tf\nbar\ta.rs\t2;\"\tf\n",
    )
    .unwrap();
    let table = TagTable::load(&ctags_path).unwrap();
    assert_eq!(table.len(), 2);
    assert_eq!(table.exact("foo")[0].resolve_line(), 0);
    assert_eq!(table.exact("bar")[0].resolve_line(), 1);
    assert!(matches!(
        table.exact("foo")[0].location,
        TagLocation::Pattern(_)
    ));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn find_tag_jumps_and_pops_tag_mark() {
    let dir = temp_dir("jump");
    let a = dir.join("a.rs");
    let b = dir.join("b.rs");
    fs::write(&a, "fn foo() {}\nfn other() {}\n").unwrap();
    fs::write(&b, "call foo here").unwrap();
    fs::write(
        dir.join("TAGS"),
        "\x0c\na.rs,32\nfn foo() {}\x7ffoo\x011,0\nfn other() {}\x7fother\x0212\n",
    )
    .unwrap();
    let table = TagTable::load(&dir.join("TAGS")).unwrap();

    let mut ed = Editor::new(100, 20);
    ed.open_file(&b).unwrap();
    ed.active_buffer_mut().point = 5;
    ed.tags = Some(table);

    ed.handle_key(KeyStroke::meta('.'));
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert_eq!(ed.active_buffer().path.as_deref(), Some(a.as_path()));
    let line = {
        let buf = ed.active_buffer_mut();
        buf.text.pos_to_line(buf.point)
    };
    assert_eq!(line, 0);

    ed.handle_key(KeyStroke::meta(','));
    assert_eq!(ed.active_buffer().path.as_deref(), Some(b.as_path()));
    assert_eq!(ed.active_buffer().point, 5);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn find_tag_with_multiple_definitions_uses_fido_selection() {
    let dir = temp_dir("multi");
    let a = dir.join("a.rs");
    let b = dir.join("b.rs");
    let c = dir.join("c.rs");
    fs::write(&a, "fn dup() {}\n").unwrap();
    fs::write(&b, "dup").unwrap();
    fs::write(&c, "x\ny\nfn dup() {}\n").unwrap();
    fs::write(
        dir.join("TAGS"),
        "\x0c\na.rs,12\nfn dup() {}\x7fdup\x011,0\n\x0c\nc.rs,22\nx\x7fnotdup\x011,0\nfn dup() {}\x7fdup\x013,12\n",
    )
    .unwrap();
    let table = TagTable::load(&dir.join("TAGS")).unwrap();
    let mut ed = Editor::new(100, 20);
    ed.open_file(&b).unwrap();
    ed.tags = Some(table);

    ed.handle_key(KeyStroke::meta('.'));
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert!(ed.minibuffer.is_some());
    assert_eq!(ed.minibuffer.as_ref().unwrap().source_candidates.len(), 2);
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert_eq!(ed.active_buffer().path.as_deref(), Some(a.as_path()));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn tags_feed_completion_candidates() {
    let dir = temp_dir("complete");
    let src = dir.join("x.rs");
    fs::write(&src, "fo").unwrap();
    fs::write(dir.join("a.rs"), "fn foo() {}\nfn foobar() {}\n").unwrap();
    fs::write(
        dir.join("TAGS"),
        "\x0c\na.rs,28\nfn foo() {}\x7ffoo\x011,0\nfn foobar() {}\x7ffoobar\x012,12\n",
    )
    .unwrap();
    let table = TagTable::load(&dir.join("TAGS")).unwrap();
    let mut ed = Editor::new(100, 20);
    ed.open_file(&src).unwrap();
    ed.active_buffer_mut().point = 2;
    ed.tags = Some(table);
    let ctx = context_at(ed.active_buffer_mut(), 2).unwrap();
    assert_eq!(ctx.prefix, "fo");
    let cands = candidates_for(&ed, &ctx, true);
    let names: Vec<&str> = cands.iter().map(|c| c.display.as_str()).collect();
    assert!(names.contains(&"foo"), "{names:?}");
    assert!(names.contains(&"foobar"), "{names:?}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn visit_tags_table_command_loads_file() {
    let dir = temp_dir("visit");
    let src = dir.join("x.rs");
    fs::write(&src, "x").unwrap();
    fs::write(
        dir.join("TAGS"),
        "\x0c\nx.rs,1\nx\x7fx\x011,0\n",
    )
    .unwrap();
    let mut ed = Editor::new(100, 20);
    ed.open_file(&src).unwrap();
    ed.execute_command(CommandId::VisitTagsTable, None);
    ed.handle_key(KeyStroke::new(false, false, false, Key::Enter));
    assert_eq!(ed.tags.as_ref().map(TagTable::len), Some(1));
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn generate_tags_uses_external_ctags_when_available() {
    if Command::new("ctags").arg("--version").output().is_err() {
        return;
    }
    let dir = temp_dir("generate");
    let src = dir.join("demo.rs");
    fs::write(&src, "fn generated_symbol() {}\n").unwrap();
    let mut ed = Editor::new(100, 20);
    ed.open_file(&src).unwrap();
    ed.execute_command(CommandId::GenerateTags, None);
    assert!(dir.join("TAGS").exists());
    let table = ed.tags.as_ref().expect("tags loaded");
    assert_eq!(table.exact("generated_symbol").len(), 1);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn parses_etags_headers_without_size_or_with_commas() {
    let dir = temp_dir("header_edges");
    let name = "with,comma.rs";
    fs::write(dir.join(name), "fn foo() {}\nfn bar() {}\n").unwrap();
    fs::write(
        dir.join("TAGS"),
        "\x0c\nwith,comma.rs\nfn foo() {}\x7ffoo\x011,0\nfn bar() {}\x7fbar\x012,12\n",
    )
    .unwrap();
    let table = TagTable::load(&dir.join("TAGS")).unwrap();
    assert_eq!(table.len(), 2);
    assert_eq!(table.exact("foo")[0].file, dir.join(name));
    assert_eq!(table.exact("bar")[0].resolve_line(), 1);

    let ctags = dir.join("tags");
    fs::write(&ctags, "bar\twith,comma.rs\t/^fn bar() {}$/;\"\tf\n").unwrap();
    let table = TagTable::load(&ctags).unwrap();
    assert_eq!(table.exact("bar")[0].resolve_line(), 1);
    let _ = fs::remove_dir_all(&dir);
}
