use std::env;
use std::fs;
use std::time::Instant;

use cemacs::buffer::{Buffer, BufferId};

fn cpu_ticks() -> Option<(u64, u64)> {
    let stat = fs::read_to_string("/proc/self/stat").ok()?;
    let (_, rest) = stat.rsplit_once(')')?;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    Some((fields.get(11)?.parse().ok()?, fields.get(12)?.parse().ok()?))
}

fn peak_rss_kb() -> Option<u64> {
    let status = fs::read_to_string("/proc/self/status").ok()?;
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmHWM:") {
            return rest.split_whitespace().next()?.parse().ok();
        }
    }
    None
}

// Ops u know my user name :()
fn main() {
    let path = env::args()
        .nth(1)
        .or_else(|| env::var("CEMACS_BENCH_FILE").ok())
        .unwrap_or_else(|| {
            "/home/chung/opt/sqlite-amalgamation-3540100/sqlite3.c".to_string()
        });
    let bytes = fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
    let t0 = Instant::now();
    let mut buf = Buffer::from_file(BufferId(1), "bench.c", std::path::Path::new(&path))
        .expect("open benchmark file");
    let open_time = t0.elapsed();
    let lines = buf.text.line_count();
    let mode = buf.major_mode;

    let (u0, s0) = cpu_ticks().unwrap_or((0, 0));
    let t1 = Instant::now();
    let mut span_count = 0usize;
    for line in 0..lines {
        span_count += buf.syntax_spans_at(line).len();
    }
    let highlight_time = t1.elapsed();
    let (u1, s1) = cpu_ticks().unwrap_or((u0, s0));

    let cpu_secs = (u1.saturating_sub(u0) + s1.saturating_sub(s0)) as f64 / 100.0;
    let lines_per_sec = lines as f64 / highlight_time.as_secs_f64().max(f64::EPSILON);
    let mb_per_sec = bytes as f64 / 1_048_576.0 / highlight_time.as_secs_f64().max(f64::EPSILON);

    println!("file: {path}");
    println!("mode: {mode:?}, lines: {lines}, bytes: {bytes}");
    println!("open: {open_time:.3?}");
    println!("highlight: {highlight_time:.3?} (cpu~{cpu_secs:.3}s)");
    println!("spans: {span_count}, throughput: {lines_per_sec:.0} lines/s, {mb_per_sec:.2} MiB/s");
    if let Some(rss) = peak_rss_kb() {
        println!("peak RSS: {rss} kB");
    }
}