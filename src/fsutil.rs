use std::ffi::OsString;
use std::fs::{self, OpenOptions};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Resolve symlinks for a path that is about to be written, including a
/// dangling symlink (whose target does not exist yet). Writing through a
/// symlink should update the target rather than replacing the link itself.
fn resolve_write_target(path: &Path) -> io::Result<PathBuf> {
    let mut current = path.to_path_buf();
    for _ in 0..40 {
        match fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => {
                let link = fs::read_link(&current)?;
                current = if link.is_absolute() {
                    link
                } else {
                    current
                        .parent()
                        .filter(|p| !p.as_os_str().is_empty())
                        .unwrap_or(Path::new("."))
                        .join(link)
                };
            }
            _ => return Ok(current),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "too many levels of symbolic links",
    ))
}

fn sibling_temp_path(target: &Path, parent: &Path, attempt: u64) -> io::Result<PathBuf> {
    let name = target.file_name().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "path has no file name")
    })?;
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let mut temp_name = OsString::from(".");
    temp_name.push(name);
    temp_name.push(format!(
        ".cemacs-tmp-{}-{seq}-{nanos}-{attempt}",
        std::process::id()
    ));
    Ok(parent.join(temp_name))
}

/// Return a unique sibling path in `dir` suitable for temporarily moving a
/// file or directory aside. Uses pid + process-local counter + time instead of
/// a check-then-use existence test.
pub fn unique_temp_path(dir: &Path, tag: &str) -> PathBuf {
    let seq = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    dir.join(format!(
        ".__cemacs_{tag}_tmp_{}_{seq}_{nanos}__",
        std::process::id()
    ))
}

/// Atomically replace (or create) `path` with `bytes`.
///
/// The data is written to a uniquely named temp file in the same directory,
/// permissions of an existing target are preserved, the file is synced, and
/// the temp is renamed over the target. Symlinks are followed so the link
/// itself is preserved. On failure the temp file is removed.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    atomic_write_with(path, |out| out.write_all(bytes))
}

/// Atomically replace (or create) `path` using a streaming writer callback.
/// Same temp-file, permissions, sync, rename, and symlink semantics as
/// [`atomic_write`], without requiring the full payload in memory.
pub fn atomic_write_with<F>(path: &Path, write: F) -> io::Result<()>
where
    F: FnOnce(&mut dyn Write) -> io::Result<()>,
{
    let target = resolve_write_target(path)?;
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;

    let existing_perms = match fs::metadata(&target) {
        Ok(meta) => Some(meta.permissions()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(e),
    };

    let (mut file, temp_path) = {
        let mut attempt = 0u64;
        loop {
            let temp_path = sibling_temp_path(&target, parent, attempt)?;
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temp_path)
            {
                Ok(file) => break (file, temp_path),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists && attempt < 100 => {
                    attempt += 1;
                }
                Err(e) => return Err(e),
            }
        }
    };

    let write_result = (|| -> io::Result<()> {
        if let Some(perms) = existing_perms {
            file.set_permissions(perms)?;
        }
        {
            let mut writer = BufWriter::new(&mut file);
            write(&mut writer)?;
            writer.flush()?;
        }
        file.sync_all()
    })();
    drop(file);

    let result = write_result.and_then(|()| fs::rename(&temp_path, &target));
    if result.is_ok() {
        #[cfg(unix)]
        {
            // Best-effort directory sync so the rename survives a crash.
            if let Ok(dir) = fs::File::open(parent) {
                let _ = dir.sync_all();
            }
        }
    } else {
        let _ = fs::remove_file(&temp_path);
    }
    result
}
