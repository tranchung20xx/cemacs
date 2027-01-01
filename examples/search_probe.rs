use std::path::Path;
use std::time::Instant;
use cemacs::editor::Editor;
use cemacs::keymap::{Key, KeyStroke};

fn main() {
    let path = Path::new("/home/chung/opt/sqlite-amalgamation-3540100/sqlite3.c");
    let mut ed = Editor::new(120, 40);
    ed.open_file(path).unwrap();
    ed.active_buffer_mut().point = 0;
    let t = Instant::now();
    ed.handle_key(KeyStroke::ctrl('s'));
    println!("ctrl-s: {:?}", t.elapsed());
    for c in "sqlite3".chars() {
        let t = Instant::now();
        ed.handle_key(KeyStroke::char(c));
        println!("{c}: {:?} matches={} point={}", t.elapsed(), ed.isearch.as_ref().map(|s| s.matches.len()).unwrap_or(0), ed.active_buffer().point);
    }
    ed.handle_key(KeyStroke::ctrl('g'));

    // fresh uppercase SELECT
    let mut ed = Editor::new(120, 40);
    ed.open_file(path).unwrap();
    ed.active_buffer_mut().point = 0;
    ed.handle_key(KeyStroke::ctrl('s'));
    for c in "SELECT".chars() {
        let t = Instant::now();
        ed.handle_key(KeyStroke::char(c));
        println!("{c}: {:?} matches={} point={}", t.elapsed(), ed.isearch.as_ref().map(|s| s.matches.len()).unwrap_or(0), ed.active_buffer().point);
    }
    // fresh middle lowercase
    let mut ed = Editor::new(120, 40);
    ed.open_file(path).unwrap();
    let text = ed.active_buffer().text.to_string();
    let b = text.find("sqlite3VdbeExec").unwrap();
    let p = ed.active_buffer().text.byte_to_char(b);
    ed.active_buffer_mut().point = p;
    let t = Instant::now();
    let snap = ed.active_buffer_mut().search_text_snapshot().len();
    println!("snapshot: {:?} len={snap}", t.elapsed());
    ed.handle_key(KeyStroke::ctrl('s'));
    for c in "sqlite3".chars() {
        let t = Instant::now();
        ed.handle_key(KeyStroke::char(c));
        println!("mid {c}: {:?} matches={} point={}", t.elapsed(), ed.isearch.as_ref().map(|s| s.matches.len()).unwrap_or(0), ed.active_buffer().point);
    }
    let _ = Key::Enter;
}
