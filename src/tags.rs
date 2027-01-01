use std::fs::{self, File};
use std::io::{self, BufRead, BufReader};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TagLocation {
    /// 1-based line number.
    Line(usize),
    /// Byte offset from the start of the tag file.
    ByteOffset(usize),
    /// Source text pattern for fallback line lookup.
    Pattern(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TagEntry {
    pub name: String,
    pub file: PathBuf,
    pub location: TagLocation,
}

impl TagEntry {
    /// Resolve the entry to a zero-based line number in its source file.
    pub fn resolve_line(&self) -> usize {
        match &self.location {
            TagLocation::Line(line) => line.saturating_sub(1),
            TagLocation::ByteOffset(offset) => line_for_byte_offset(&self.file, *offset),
            TagLocation::Pattern(pattern) => line_for_pattern(&self.file, pattern),
        }
    }
}

fn line_for_byte_offset(path: &Path, offset: usize) -> usize {
    let Ok(bytes) = fs::read(path) else {
        return 0;
    };
    let end = offset.min(bytes.len());
    bytes[..end].iter().filter(|&&b| b == b'\n').count()
}

fn line_for_pattern(path: &Path, pattern: &str) -> usize {
    let Ok(file) = File::open(path) else {
        return 0;
    };
    let mut reader = BufReader::new(file);
    let mut line = String::new();
    let mut line_no = 0usize;
    loop {
        line.clear();
        match reader.read_line(&mut line) {
            Ok(0) => return 0,
            Ok(_) => {
                if line.contains(pattern) {
                    return line_no;
                }
                line_no += 1;
            }
            Err(_) => return 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct TagTable {
    pub tags_file: PathBuf,
    /// Sorted by `name` so exact lookups and prefix ranges are cheap.
    entries: Vec<TagEntry>,
}

impl TagTable {
    pub fn load(path: &Path) -> io::Result<Self> {
        let bytes = fs::read(path)?;
        let text = String::from_utf8_lossy(&bytes);
        let root = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut entries = if text.contains('\x0c') || text.contains('\x7f') {
            parse_etags(&text, root)
        } else {
            parse_ctags(&text, root)
        };
        entries.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.file.cmp(&b.file)));
        Ok(Self {
            tags_file: path.to_path_buf(),
            entries,
        })
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// All definitions for an exact tag name.
    pub fn exact(&self, name: &str) -> &[TagEntry] {
        let start = self.entries.partition_point(|e| e.name.as_str() < name);
        let end = start + self.entries[start..]
            .iter()
            .take_while(|e| e.name == name)
            .count();
        &self.entries[start..end]
    }

    /// Distinct tag names starting with `prefix`, up to `limit`.
    pub fn names_with_prefix(&self, prefix: &str, limit: usize) -> Vec<String> {
        let mut out = Vec::new();
        let start = self.entries.partition_point(|e| e.name.as_str() < prefix);
        for entry in &self.entries[start..] {
            if !entry.name.starts_with(prefix) {
                break;
            }
            if out.last().map(String::as_str) != Some(entry.name.as_str()) {
                out.push(entry.name.clone());
                if out.len() >= limit {
                    break;
                }
            }
        }
        out
    }
}

fn resolve_tag_file(raw: &str, root: &Path) -> PathBuf {
    let path = Path::new(raw);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        root.join(path)
    }
}

fn parse_etags(text: &str, root: &Path) -> Vec<TagEntry> {
    let mut entries = Vec::new();
    let mut current_file: Option<PathBuf> = None;
    let mut expecting_header = false;
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(rest) = line.strip_prefix('\x0c') {
            if rest.is_empty() {
                expecting_header = true;
            } else {
                if let Some(file) = parse_etags_header(rest, root) {
                    current_file = Some(file);
                }
                expecting_header = false;
            }
            continue;
        }
        if expecting_header {
            expecting_header = false;
            if let Some(file) = parse_etags_header(line, root) {
                current_file = Some(file);
            }
            continue;
        }
        let Some(file) = current_file.as_ref() else {
            continue;
        };
        let Some((_, rhs)) = line.rsplit_once('\x7f') else {
            continue;
        };
        let Some((name, loc)) = rhs.split_once('\x01') else {
            continue;
        };
        if name.is_empty() {
            continue;
        }
        let mut parts = loc.split(',');
        let line_no = parts.next().and_then(|s| s.trim().parse::<usize>().ok());
        let byte_offset = parts.next().and_then(|s| s.trim().parse::<usize>().ok());
        let location = if let Some(offset) = byte_offset {
            TagLocation::ByteOffset(offset)
        } else if let Some(line) = line_no {
            TagLocation::Line(line)
        } else {
            continue;
        };
        entries.push(TagEntry {
            name: name.to_string(),
            file: file.clone(),
            location,
        });
    }
    entries
}

fn parse_etags_header(header: &str, root: &Path) -> Option<PathBuf> {
    let header = header.trim_end_matches(['\r', '\n']);
    // Standard headers are `filename,size`. Treat a trailing comma-separated
    // number as the size only when present so filenames containing commas
    // and simplified headers without a size both parse correctly.
    let name = match header.rsplit_once(',') {
        Some((name, size))
            if !size.is_empty() && size.chars().all(|c| c.is_ascii_digit()) =>
        {
            name
        }
        _ => header,
    };
    if name.is_empty() {
        return None;
    }
    Some(resolve_tag_file(name, root))
}

fn unescape_pattern(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut chars = pattern.chars();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(next) = chars.next() {
                out.push(next);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

fn parse_ctags_excmd(raw: &str) -> Option<TagLocation> {
    let excmd = raw.split('\t').next().unwrap_or(raw).trim_end_matches(";\"");
    if excmd.is_empty() {
        return None;
    }
    if let Ok(line) = excmd.parse::<usize>() {
        return Some(TagLocation::Line(line));
    }
    let mut chars = excmd.chars();
    let delim = chars.next()?;
    if delim != '/' && delim != '?' {
        return None;
    }
    let rest = excmd.strip_prefix(delim)?;
    let body = rest.strip_suffix(delim).unwrap_or(rest);
    let body = body.strip_prefix('^').unwrap_or(body);
    let body = body.strip_suffix('$').unwrap_or(body);
    let pattern = unescape_pattern(body);
    if pattern.is_empty() {
        None
    } else {
        Some(TagLocation::Pattern(pattern))
    }
}

fn parse_ctags(text: &str, root: &Path) -> Vec<TagEntry> {
    let mut entries = Vec::new();
    for raw in text.lines() {
        let line = raw.trim_end_matches('\r');
        if line.is_empty() || line.starts_with("!_TAG_") {
            continue;
        }
        let mut fields = line.splitn(3, '\t');
        let Some(name) = fields.next() else {
            continue;
        };
        let Some(file) = fields.next() else {
            continue;
        };
        let Some(excmd) = fields.next() else {
            continue;
        };
        if name.is_empty() || file.is_empty() {
            continue;
        }
        let Some(location) = parse_ctags_excmd(excmd) else {
            continue;
        };
        entries.push(TagEntry {
            name: name.to_string(),
            file: resolve_tag_file(file, root),
            location,
        });
    }
    entries
}
