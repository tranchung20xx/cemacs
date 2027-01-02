use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;
use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::buffer::{FileStamp, file_stamp};

#[cfg(unix)]
fn meta_mode_bits(meta: &fs::Metadata, _is_dir: bool) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    // Include setuid/setgid/sticky so an unchanged wdired row round-trips.
    meta.permissions().mode() & 0o7777
}

#[cfg(not(unix))]
fn meta_mode_bits(meta: &fs::Metadata, is_dir: bool) -> u32 {
    let base = if is_dir { 0o755 } else { 0o644 };
    if meta.permissions().readonly() {
        base & !0o222
    } else {
        base
    }
}

#[cfg(unix)]
fn meta_mtime_secs(meta: &fs::Metadata) -> i64 {
    use std::os::unix::fs::MetadataExt;
    meta.mtime()
}

#[cfg(windows)]
fn meta_mtime_secs(meta: &fs::Metadata) -> i64 {
    use std::os::windows::fs::MetadataExt;
    // Windows FILETIME is 100ns ticks since 1601-01-01.
    const EPOCH_DIFF_100NS: u64 = 116_444_736_000 * 10_000_000;
    (meta.last_write_time().saturating_sub(EPOCH_DIFF_100NS) / 10_000_000) as i64
}

#[cfg(not(any(unix, windows)))]
fn meta_mtime_secs(meta: &fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Apply Unix-style permission bits to `path`. On Windows only the read-only
/// bit is approximated.
pub fn set_permissions_mode(path: &Path, mode: u32) -> io::Result<()> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(mode))
    }
    #[cfg(not(unix))]
    {
        let mut perms = fs::metadata(path)?.permissions();
        perms.set_readonly(mode & 0o222 == 0);
        fs::set_permissions(path, perms)
    }
}

pub fn create_symlink(target: &Path, link: &Path) -> io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(target, link)
    }
    #[cfg(windows)]
    {
        std::os::windows::fs::symlink_file(target, link)
            .or_else(|_| std::os::windows::fs::symlink_dir(target, link))
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = (target, link);
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "symlinks unsupported",
        ))
    }
}

pub const HEADER_LINES: usize = 1;
pub const NAME_COL: usize = 35;

/// Format a byte count in human-readable `ls -h` style (base 1024).
pub fn format_size(bytes: u64) -> String {
    let mut out = String::new();
    write_size(&mut out, bytes);
    out
}

fn write_size(out: &mut String, bytes: u64) {
    const UNITS: [&str; 5] = ["B", "K", "M", "G", "T"];
    if bytes < 1024 {
        let _ = write!(out, "{bytes}");
        return;
    }
    let mut value = bytes as f64;
    let mut unit = 0usize;
    while value >= 1024.0 && unit + 1 < UNITS.len() {
        value /= 1024.0;
        unit += 1;
    }
    if value >= 10.0 {
        let _ = write!(out, "{value:.0}{}", UNITS[unit]);
    } else {
        let _ = write!(out, "{value:.1}{}", UNITS[unit]);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EntryMark {
    #[default]
    None,
    Marked,
    Deleted,
}

impl EntryMark {
    pub fn as_char(self) -> char {
        match self {
            EntryMark::None => ' ',
            EntryMark::Marked => '*',
            EntryMark::Deleted => 'D',
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DiredSort {
    #[default]
    Name,
    Mtime,
    Size,
    Ext,
}

impl DiredSort {
    pub fn next(self) -> Self {
        match self {
            DiredSort::Name => DiredSort::Mtime,
            DiredSort::Mtime => DiredSort::Size,
            DiredSort::Size => DiredSort::Ext,
            DiredSort::Ext => DiredSort::Name,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            DiredSort::Name => "name",
            DiredSort::Mtime => "mtime",
            DiredSort::Size => "size",
            DiredSort::Ext => "ext",
        }
    }
}

#[derive(Debug, Clone)]
pub struct DiredEntry {
    pub name: String,
    pub is_dir: bool,
    pub is_symlink: bool,
    pub symlink_target: Option<String>,
    pub mode_bits: u32,
    pub size: u64,
    pub mtime_secs: i64,
    pub mark: EntryMark,
}

#[derive(Debug, Clone)]
pub struct WdiredSnapshotItem {
    pub name: String,
    pub mode_bits: u32,
    pub symlink_target: Option<String>,
    pub is_symlink: bool,
}

#[derive(Debug, Clone)]
pub struct WdiredState {
    pub snapshot: Vec<WdiredSnapshotItem>,
    pub original_buffer_text: String,
}

#[derive(Debug, Clone)]
pub struct DiredState {
    pub dir: PathBuf,
    pub entries: Vec<DiredEntry>,
    pub sort_by: DiredSort,
    pub sort_reverse: bool,
    pub show_dotfiles: bool,
    pub wdired: Option<WdiredState>,
    /// Stamp of the directory itself, used to skip full rescans when only
    /// in-place metadata checks are needed.
    dir_stamp: Option<FileStamp>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WdiredSummary {
    pub renamed: usize,
    pub chmod_changed: usize,
    pub symlinks_changed: usize,
}

impl DiredState {
    pub fn new(dir: PathBuf) -> io::Result<Self> {
        let dir = fs::canonicalize(&dir).unwrap_or(dir);
        let sort_by = DiredSort::Name;
        let sort_reverse = false;
        let show_dotfiles = true;
        let entries = read_directory(&dir, sort_by, sort_reverse, show_dotfiles)?;
        let dir_stamp = file_stamp(&dir);
        Ok(Self {
            dir,
            entries,
            sort_by,
            sort_reverse,
            show_dotfiles,
            wdired: None,
            dir_stamp,
        })
    }

    pub fn refresh(&mut self) -> io::Result<()> {
        let entries = read_directory(&self.dir, self.sort_by, self.sort_reverse, self.show_dotfiles)?;
        self.dir_stamp = file_stamp(&self.dir);
        self.apply_entries(entries);
        Ok(())
    }

    fn entry_metadata_matches(&self, path: &Path, entry: &DiredEntry) -> bool {
        let Ok(meta) = fs::symlink_metadata(path) else {
            return false;
        };
        let ft = meta.file_type();
        // Directory-ness follows symlinks (a link to a directory opens as a
        // directory), while mode/size/mtime come from the link itself.
        let resolved_is_dir = if ft.is_symlink() {
            fs::metadata(path).map(|m| m.is_dir()).unwrap_or(false)
        } else {
            ft.is_dir()
        };
        if resolved_is_dir != entry.is_dir
            || ft.is_symlink() != entry.is_symlink
            || meta_mode_bits(&meta, entry.is_dir) != entry.mode_bits
            || meta.len() != entry.size
            || meta_mtime_secs(&meta) != entry.mtime_secs
        {
            return false;
        }
        if entry.is_symlink {
            let target = fs::read_link(path)
                .ok()
                .map(|p| p.to_string_lossy().to_string());
            if target != entry.symlink_target {
                return false;
            }
        }
        true
    }

    /// Refresh only when the directory contents/metadata changed. Returns
    /// whether `self.entries` was updated.
    pub fn refresh_if_changed(&mut self) -> io::Result<bool> {
        let stamp = file_stamp(&self.dir);
        let dir_changed = stamp != self.dir_stamp;
        if !dir_changed {
            let mut path = self.dir.clone();
            let unchanged = self.entries.iter().all(|entry| {
                path.push(&entry.name);
                let matches = self.entry_metadata_matches(&path, entry);
                path.pop();
                matches
            });
            if unchanged {
                return Ok(false);
            }
        }

        let entries = read_directory(&self.dir, self.sort_by, self.sort_reverse, self.show_dotfiles)?;
        self.dir_stamp = file_stamp(&self.dir);
        let unchanged = entries.len() == self.entries.len()
            && entries.iter().zip(&self.entries).all(|(new, old)| {
                new.name == old.name
                    && new.is_dir == old.is_dir
                    && new.is_symlink == old.is_symlink
                    && new.symlink_target == old.symlink_target
                    && (is_dot_entry(&new.name)
                        || (new.mode_bits == old.mode_bits
                            && new.size == old.size
                            && new.mtime_secs == old.mtime_secs))
            });
        if unchanged {
            return Ok(false);
        }
        self.apply_entries(entries);
        Ok(true)
    }

    fn apply_entries(&mut self, mut entries: Vec<DiredEntry>) {
        let prev_marks: HashMap<String, EntryMark> = self
            .entries
            .iter()
            .filter(|e| e.mark != EntryMark::None)
            .map(|e| (e.name.clone(), e.mark))
            .collect();
        for e in &mut entries {
            if let Some(&m) = prev_marks.get(&e.name) {
                e.mark = m;
            }
        }
        self.entries = entries;
    }

    pub fn entry_at_line(&self, line: usize) -> Option<&DiredEntry> {
        if line < HEADER_LINES {
            return None;
        }
        self.entries.get(line - HEADER_LINES)
    }

    pub fn entry_at_line_mut(&mut self, line: usize) -> Option<&mut DiredEntry> {
        if line < HEADER_LINES {
            return None;
        }
        self.entries.get_mut(line - HEADER_LINES)
    }

    pub fn render_text(&self) -> String {
        let mut out = format!("  {}:", self.dir.display());
        out.reserve(self.entries.len().saturating_mul(64));
        let now = current_unix_secs();
        for e in &self.entries {
            out.push('\n');
            write_entry_line(&mut out, e, now);
        }
        out
    }

    pub fn snapshot_for_wdired(&self, original_buffer_text: String) -> WdiredState {
        let snapshot = self
            .entries
            .iter()
            .map(|e| WdiredSnapshotItem {
                name: e.name.clone(),
                mode_bits: e.mode_bits,
                symlink_target: e.symlink_target.clone(),
                is_symlink: e.is_symlink,
            })
            .collect();
        WdiredState {
            snapshot,
            original_buffer_text,
        }
    }
}

pub fn is_dot_entry(name: &str) -> bool {
    matches!(name, "." | "..")
}

fn make_dot_entry(dir: &Path, name: &str) -> Option<DiredEntry> {
    let meta = fs::symlink_metadata(dir.join(name)).ok()?;
    Some(DiredEntry {
        name: name.to_string(),
        is_dir: true,
        is_symlink: false,
        symlink_target: None,
        mode_bits: meta_mode_bits(&meta, true),
        size: meta.len(),
        mtime_secs: meta_mtime_secs(&meta),
        mark: EntryMark::None,
    })
}

pub fn read_directory(
    dir: &Path,
    sort_by: DiredSort,
    reverse: bool,
    show_dotfiles: bool,
) -> io::Result<Vec<DiredEntry>> {
    let mut entries = Vec::new();
    for item in fs::read_dir(dir)? {
        let Ok(item) = item else { continue };
        let name = item.file_name().to_string_lossy().to_string();
        if !show_dotfiles && name.starts_with('.') {
            continue;
        }
        let path = item.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        let ft = meta.file_type();
        let is_symlink = ft.is_symlink();
        // Follow symlinks to decide whether this entry is a directory; keep
        // link metadata below for mode/size/mtime display.
        let is_dir = if is_symlink {
            fs::metadata(&path).map(|m| m.is_dir()).unwrap_or(false)
        } else {
            ft.is_dir()
        };
        let symlink_target = if is_symlink {
            fs::read_link(&path)
                .ok()
                .map(|p| p.to_string_lossy().to_string())
        } else {
            None
        };
        entries.push(DiredEntry {
            name,
            is_dir,
            is_symlink,
            symlink_target,
            mode_bits: meta_mode_bits(&meta, is_dir),
            size: meta.len(),
            mtime_secs: meta_mtime_secs(&meta),
            mark: EntryMark::None,
        });
    }

    if sort_by == DiredSort::Name {
        if reverse {
            entries.sort_by_cached_key(|e| Reverse(e.name.to_lowercase()));
        } else {
            entries.sort_by_cached_key(|e| e.name.to_lowercase());
        }
    } else {
        entries.sort_by(|a, b| {
            let ord = match sort_by {
                DiredSort::Name => unreachable!(),
                DiredSort::Mtime => b
                    .mtime_secs
                    .cmp(&a.mtime_secs)
                    .then_with(|| a.name.cmp(&b.name)),
                DiredSort::Size => b.size.cmp(&a.size).then_with(|| a.name.cmp(&b.name)),
                DiredSort::Ext => {
                    let ea = Path::new(&a.name)
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("");
                    let eb = Path::new(&b.name)
                        .extension()
                        .and_then(|s| s.to_str())
                        .unwrap_or("");
                    ea.cmp(eb).then_with(|| a.name.cmp(&b.name))
                }
            };
            if reverse { ord.reverse() } else { ord }
        });
    }

    let mut all = Vec::with_capacity(entries.len() + 2);
    if let Some(dot) = make_dot_entry(dir, ".") {
        all.push(dot);
    }
    if let Some(dotdot) = make_dot_entry(dir, "..") {
        all.push(dotdot);
    }
    all.extend(entries);
    Ok(all)
}

pub fn format_mode_bits(mode: u32, is_dir: bool, is_symlink: bool) -> String {
    let mut s = String::with_capacity(10);
    write_mode_bits(&mut s, mode, is_dir, is_symlink);
    s
}

fn write_mode_bits(s: &mut String, mode: u32, is_dir: bool, is_symlink: bool) {
    s.push(if is_symlink {
        'l'
    } else if is_dir {
        'd'
    } else {
        '-'
    });
    let specials = [0o4000u32, 0o2000, 0o1000];
    for (idx, shift) in [6, 3, 0].into_iter().enumerate() {
        let bits = (mode >> shift) & 0o7;
        s.push(if bits & 4 != 0 { 'r' } else { '-' });
        s.push(if bits & 2 != 0 { 'w' } else { '-' });
        let exec = bits & 1 != 0;
        let special = mode & specials[idx] != 0;
        let marker = match (idx, exec, special) {
            (0 | 1, true, true) => 's',
            (0 | 1, false, true) => 'S',
            (2, true, true) => 't',
            (2, false, true) => 'T',
            (_, true, false) => 'x',
            _ => '-',
        };
        s.push(marker);
    }
}

pub fn parse_mode_bits(perms: &str) -> Option<u32> {
    if perms.len() != 10 {
        return None;
    }
    let bytes = perms.as_bytes();
    let mut mode = 0u32;
    let shifts = [6, 3, 0];
    let specials = [0o4000u32, 0o2000, 0o1000];
    for (i, shift) in shifts.iter().enumerate() {
        let base = 1 + i * 3;
        let r = match bytes[base] {
            b'r' => 4,
            b'-' => 0,
            _ => return None,
        };
        let w = match bytes[base + 1] {
            b'w' => 2,
            b'-' => 0,
            _ => return None,
        };
        let exec_byte = bytes[base + 2];
        let (x, special) = if i < 2 {
            match exec_byte {
                b'x' => (1, false),
                b'-' => (0, false),
                b's' => (1, true),
                b'S' => (0, true),
                _ => return None,
            }
        } else {
            match exec_byte {
                b'x' => (1, false),
                b'-' => (0, false),
                b't' => (1, true),
                b'T' => (0, true),
                _ => return None,
            }
        };
        mode |= (r | w | x) << shift;
        if special {
            mode |= specials[i];
        }
    }
    Some(mode)
}

/// Convert Unix seconds to local civil time via the platform timezone
/// database. Returns `None` on platforms without localtime support or if the
/// conversion fails, so callers can fall back to UTC.
#[cfg(unix)]
fn localtime_parts(secs: i64) -> Option<(i64, u32, u32, u32, u32)> {
    let time = libc::time_t::try_from(secs).ok()?;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: `time` and `tm` are valid, properly aligned pointers for the
    // duration of the call, and `localtime_r` writes only into `tm`.
    let result = unsafe { libc::localtime_r(&time, &mut tm) };
    if result.is_null() {
        return None;
    }
    Some((
        i64::from(tm.tm_year) + 1900,
        u32::try_from(tm.tm_mon + 1).ok()?,
        u32::try_from(tm.tm_mday).ok()?,
        u32::try_from(tm.tm_hour).ok()?,
        u32::try_from(tm.tm_min).ok()?,
    ))
}

#[cfg(not(unix))]
fn localtime_parts(_secs: i64) -> Option<(i64, u32, u32, u32, u32)> {
    None
}

fn current_unix_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn write_mtime(out: &mut String, secs: i64, now_secs: i64) {
    let (year, month, day, hour, min) =
        localtime_parts(secs).unwrap_or_else(|| civil_from_unix(secs));
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let mon = MONTHS[(month.saturating_sub(1) as usize).min(11)];
    if (now_secs - secs).abs() > 180 * 86_400 {
        let _ = write!(out, "{mon} {day:>2}  {year:>4}");
    } else {
        let _ = write!(out, "{mon} {day:>2} {hour:02}:{min:02}");
    }
}

/// Howard Hinnant's civil-from-days algorithm (UTC fallback).
fn civil_from_unix(secs: i64) -> (i64, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let hour = (rem / 3600) as u32;
    let min = ((rem % 3600) / 60) as u32;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    (year, m as u32, d as u32, hour, min)
}

pub fn format_entry_line(entry: &DiredEntry) -> String {
    let mut out = String::with_capacity(64 + entry.name.len());
    write_entry_line(&mut out, entry, current_unix_secs());
    out
}

fn write_entry_line(out: &mut String, entry: &DiredEntry, now_secs: i64) {
    out.push(entry.mark.as_char());
    out.push(' ');
    write_mode_bits(out, entry.mode_bits, entry.is_dir, entry.is_symlink);
    out.push(' ');
    let size_start = out.len();
    write_size(out, entry.size);
    let size_len = out.len() - size_start;
    if size_len < 8 {
        for _ in size_len..8 {
            out.push(' ');
        }
    }
    out.push(' ');
    write_mtime(out, entry.mtime_secs, now_secs);
    out.push(' ');
    out.push_str(&entry.name);
    if let Some(target) = &entry.symlink_target {
        out.push_str(" -> ");
        out.push_str(target);
    }
}

/// Char offset where the filename begins in a dired entry line. Handles a
/// size field wider than its nominal width of 8.
pub fn entry_name_col(line: &str) -> Option<usize> {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() < 14 || chars[1] != ' ' || chars[12] != ' ' {
        return None;
    }
    let mut i = 13usize;
    while i < chars.len() && chars[i] == ' ' {
        i += 1;
    }
    let size_start = i;
    while i < chars.len() && chars[i] != ' ' {
        i += 1;
    }
    if i == size_start {
        return None;
    }
    while i < chars.len() && chars[i] == ' ' {
        i += 1;
    }
    let date_end = i.checked_add(12)?;
    if date_end >= chars.len() || chars[date_end] != ' ' {
        return None;
    }
    Some(date_end + 1)
}

/// Parse a wdired entry line into `(perms, name, symlink_target)`.
/// Layout: `{mark} {perms:10} {size:>8} {Mon DD HH:MM} {name}[ -> target]`
pub fn parse_wdired_line(line: &str) -> Option<(String, String, Option<String>)> {
    let name_col = entry_name_col(line)?;
    let chars: Vec<char> = line.chars().collect();
    let perms: String = chars.get(2..12)?.iter().collect();
    let rest: String = chars.get(name_col..)?.iter().collect();
    if rest.is_empty() {
        return None;
    }
    if perms.starts_with('l')
        && let Some((name, target)) = rest.split_once(" -> ")
    {
        return Some((perms, name.to_string(), Some(target.to_string())));
    }
    let mut name = rest.to_string();
    if perms.starts_with('d')
        && let Some(stripped) = name.strip_suffix('/')
    {
        name = stripped.to_string();
    }
    Some((perms, name, None))
}

/// Validate and apply wdired changes to disk safely (swap-safe renames + collision checks).
pub fn apply_wdired_changes(
    dir: &Path,
    snapshot: &[WdiredSnapshotItem],
    new_lines: &[String],
) -> Result<WdiredSummary, String> {
    // Allow trailing empty line from final newline.
    let trimmed_lines: &[String] = if new_lines.last().is_some_and(|l| l.is_empty())
        && new_lines.len() == HEADER_LINES + snapshot.len() + 1
    {
        &new_lines[..new_lines.len() - 1]
    } else {
        new_lines
    };

    if trimmed_lines.len() != HEADER_LINES + snapshot.len() {
        return Err(format!(
            "WDired: expected {} lines (got {}); do not add or delete lines",
            HEADER_LINES + snapshot.len(),
            trimmed_lines.len()
        ));
    }

    let mut renames: Vec<(usize, PathBuf, PathBuf)> = Vec::new();
    // (new path, new mode, original mode)
    let mut chmods: Vec<(PathBuf, u32, u32)> = Vec::new();
    // (new path, new target, original target)
    let mut symlinks: Vec<(PathBuf, String, String)> = Vec::new();

    let mut source_set: HashSet<PathBuf> = HashSet::new();
    let mut target_set: HashSet<PathBuf> = HashSet::new();

    for (idx, orig) in snapshot.iter().enumerate() {
        let line = &trimmed_lines[HEADER_LINES + idx];
        let (perms_str, new_name, new_target) = parse_wdired_line(line)
            .ok_or_else(|| format!("WDired: cannot parse line {}: {line}", HEADER_LINES + idx + 1))?;
        if new_name.is_empty() {
            return Err(format!(
                "WDired: empty filename on line {}",
                HEADER_LINES + idx + 1
            ));
        }

        if is_dot_entry(&orig.name) {
            if new_name != orig.name {
                return Err(format!(
                    "WDired: cannot modify . or .. entry '{}'",
                    orig.name
                ));
            }
            if let Some(new_mode) = parse_mode_bits(&perms_str)
                && new_mode != orig.mode_bits
            {
                return Err(format!(
                    "WDired: cannot modify . or .. entry '{}'",
                    orig.name
                ));
            }
            if orig.is_symlink
                && new_target.as_deref() != orig.symlink_target.as_deref()
            {
                return Err(format!(
                    "WDired: cannot modify . or .. entry '{}'",
                    orig.name
                ));
            }
            continue;
        }

        let old_path = dir.join(&orig.name);
        let new_path = if Path::new(&new_name).is_absolute() {
            PathBuf::from(&new_name)
        } else {
            dir.join(&new_name)
        };

        if new_name != orig.name {
            if !target_set.insert(new_path.clone()) {
                return Err(format!("WDired: duplicate target name '{new_name}'"));
            }
            source_set.insert(old_path.clone());
            renames.push((idx, old_path.clone(), new_path.clone()));
        }

        if let Some(new_mode) = parse_mode_bits(&perms_str)
            && !orig.is_symlink
            && new_mode != orig.mode_bits
        {
            chmods.push((new_path.clone(), new_mode, orig.mode_bits));
        }

        if orig.is_symlink
            && let Some(t) = new_target
            && orig.symlink_target.as_deref() != Some(t.as_str())
        {
            let old_target = orig.symlink_target.clone().unwrap_or_default();
            symlinks.push((new_path, t, old_target));
        }
    }

    // Check collisions against untouched existing files. Use symlink_metadata
    // so a dangling symlink at the target is still treated as existing.
    let path_exists = |p: &Path| fs::symlink_metadata(p).is_ok();
    for (_, _, dst) in &renames {
        if path_exists(dst) && !source_set.contains(dst) {
            return Err(format!(
                "WDired: target '{}' already exists",
                dst.display()
            ));
        }
    }

    // Two-phase swap-safe renames: move any source that is also someone else's target to a temp path.
    let mut temp_moves: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut final_moves: Vec<(PathBuf, PathBuf)> = Vec::new();

    for (idx, src, dst) in renames {
        if target_set.contains(&src) {
            let tmp = unique_wdired_temp_path(dir, idx);
            temp_moves.push((src, tmp.clone()));
            final_moves.push((tmp, dst));
        } else {
            final_moves.push((src, dst));
        }
    }

    let mut summary = WdiredSummary::default();
    let mut applied_temp: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut applied_final: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut applied_symlinks: Vec<(PathBuf, String)> = Vec::new();
    let mut applied_chmods: Vec<(PathBuf, u32)> = Vec::new();

    // Undo everything applied so far in reverse order. Symlink and mode
    // changes are restored at their post-rename paths before renames are
    // unwound, so the reverse rename carries the original metadata back.
    let rollback = |applied_chmods: &[(PathBuf, u32)],
                    applied_symlinks: &[(PathBuf, String)],
                    applied_final: &[(PathBuf, PathBuf)],
                    applied_temp: &[(PathBuf, PathBuf)]| {
        for (path, old_mode) in applied_chmods.iter().rev() {
            let _ = set_permissions_mode(path, *old_mode);
        }
        for (path, old_target) in applied_symlinks.iter().rev() {
            let _ = fs::remove_file(path);
            let _ = create_symlink(Path::new(old_target), path);
        }
        for (src, dst) in applied_final.iter().rev() {
            if path_exists(dst) {
                let _ = fs::rename(dst, src);
            }
        }
        for (src, tmp) in applied_temp.iter().rev() {
            if path_exists(tmp) {
                let _ = fs::rename(tmp, src);
            }
        }
    };

    for (src, tmp) in &temp_moves {
        match fs::rename(src, tmp) {
            Ok(()) => applied_temp.push((src.clone(), tmp.clone())),
            Err(e) => {
                rollback(&applied_chmods, &applied_symlinks, &applied_final, &applied_temp);
                return Err(format!("WDired: rename '{}' failed: {e}", src.display()));
            }
        }
    }
    for (src, dst) in &final_moves {
        if let Some(parent) = dst.parent()
            && !parent.as_os_str().is_empty()
            && !parent.exists()
            && let Err(e) = fs::create_dir_all(parent)
        {
            rollback(&applied_chmods, &applied_symlinks, &applied_final, &applied_temp);
            return Err(format!("WDired: cannot create '{}': {e}", parent.display()));
        }
        match fs::rename(src, dst) {
            Ok(()) => {
                applied_final.push((src.clone(), dst.clone()));
                summary.renamed += 1;
            }
            Err(e) => {
                rollback(&applied_chmods, &applied_symlinks, &applied_final, &applied_temp);
                return Err(format!(
                    "WDired: rename '{}' -> '{}' failed: {e}",
                    src.display(),
                    dst.display()
                ));
            }
        }
    }

    for (path, target, old_target) in symlinks {
        if let Err(e) = fs::remove_file(&path) {
            rollback(&applied_chmods, &applied_symlinks, &applied_final, &applied_temp);
            return Err(format!(
                "WDired: cannot replace symlink '{}': {e}",
                path.display()
            ));
        }
        // Record before creating: if create_symlink fails, rollback must still
        // restore the original link.
        applied_symlinks.push((path.clone(), old_target));
        if let Err(e) = create_symlink(Path::new(&target), &path) {
            rollback(&applied_chmods, &applied_symlinks, &applied_final, &applied_temp);
            return Err(format!(
                "WDired: symlink '{}' -> '{target}' failed: {e}",
                path.display()
            ));
        }
        summary.symlinks_changed += 1;
    }

    for (path, mode, old_mode) in chmods {
        if let Err(e) = set_permissions_mode(&path, mode) {
            rollback(&applied_chmods, &applied_symlinks, &applied_final, &applied_temp);
            return Err(format!("WDired: chmod '{}' failed: {e}", path.display()));
        }
        applied_chmods.push((path, old_mode));
        summary.chmod_changed += 1;
    }

    Ok(summary)
}

fn unique_wdired_temp_path(dir: &Path, idx: usize) -> PathBuf {
    crate::fsutil::unique_temp_path(dir, &format!("wdired_{idx}"))
}

pub fn copy_recursive(src: &Path, dst: &Path) -> io::Result<()> {
    let meta = fs::symlink_metadata(src)?;
    if meta.file_type().is_symlink() {
        let target = fs::read_link(src)?;
        create_symlink(&target, dst)?;
        return Ok(());
    }
    if meta.is_dir() {
        fs::create_dir_all(dst)?;
        for entry in fs::read_dir(src)? {
            let entry = entry?;
            copy_recursive(&entry.path(), &dst.join(entry.file_name()))?;
        }
    } else {
        fs::copy(src, dst)?;
    }
    Ok(())
}

pub fn remove_entry(path: &Path, is_dir: bool) -> io::Result<()> {
    // A symlink to a directory is reported as is_dir=true for navigation, but
    // removing it must only unlink the symlink, never its target.
    let is_symlink = fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false);
    if is_dir && !is_symlink {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

/// Resolve the XDG trash directory from environment values.
pub fn trash_dir_from(xdg_data_home: Option<&OsStr>, home: Option<&OsStr>) -> Option<PathBuf> {
    if let Some(xdg) = xdg_data_home.filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("Trash"));
    }
    if let Some(home) = home.filter(|v| !v.is_empty()) {
        return Some(
            PathBuf::from(home)
                .join(".local")
                .join("share")
                .join("Trash"),
        );
    }
    None
}

pub fn default_trash_dir() -> Option<PathBuf> {
    trash_dir_from(
        std::env::var_os("XDG_DATA_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
    )
}

fn percent_encode_path(path: &Path) -> String {
    let raw = path.to_string_lossy();
    let mut out = String::with_capacity(raw.len());
    for b in raw.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(*b, b'-' | b'_' | b'.' | b'~' | b'/') {
            out.push(*b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn deletion_date_now() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let (year, month, day, hour, min) = civil_from_unix(secs);
    let sec = secs.rem_euclid(60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{min:02}:{sec:02}")
}

/// Move `path` into the freedesktop.org trash rooted at `trash_root`,
/// returning the new location under `files/`. Writes the matching
/// `.trashinfo` entry (percent-encoded original path + deletion date).
pub fn trash_entry_in(path: &Path, trash_root: &Path) -> io::Result<PathBuf> {
    let files = trash_root.join("files");
    let info = trash_root.join("info");
    fs::create_dir_all(&files)?;
    fs::create_dir_all(&info)?;

    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()?.join(path)
    };
    let base = abs
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("unnamed")
        .to_string();
    let mut name = base.clone();
    let mut suffix = 0u32;
    while files.join(&name).exists() || info.join(format!("{name}.trashinfo")).exists() {
        suffix += 1;
        name = format!("{base}.{suffix}");
    }
    let dst = files.join(&name);
    let info_path = info.join(format!("{name}.trashinfo"));
    let info_text = format!(
        "[Trash Info]\nPath={}\nDeletionDate={}\n",
        percent_encode_path(&abs),
        deletion_date_now()
    );
    fs::write(&info_path, info_text)?;

    let moved = match fs::rename(&abs, &dst) {
        Ok(()) => Ok(()),
        Err(_) => (|| {
            let meta = fs::symlink_metadata(&abs)?;
            copy_recursive(&abs, &dst)?;
            let is_dir = meta.is_dir() && !meta.file_type().is_symlink();
            remove_entry(&abs, is_dir)
        })(),
    };
    match moved {
        Ok(()) => Ok(dst),
        Err(e) => {
            let _ = fs::remove_file(&info_path);
            Err(e)
        }
    }
}

/// Delete `path`, moving it to trash when a trash directory is available
/// (or explicitly provided) and falling back to permanent deletion.
pub fn remove_entry_trash(
    path: &Path,
    is_dir: bool,
    trash_root_override: Option<&Path>,
) -> io::Result<()> {
    let root = trash_root_override
        .map(Path::to_path_buf)
        .or_else(default_trash_dir);
    if let Some(root) = root
        && trash_entry_in(path, &root).is_ok()
    {
        return Ok(());
    }
    remove_entry(path, is_dir)
}