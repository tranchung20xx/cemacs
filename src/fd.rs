use std::path::Path;
use std::process::{Command, Stdio};

/// Exact fd invocation used by `fd-find`.
pub const FD_FIND_ARGS: &[&str] = &[
    "--type",
    "f",
    "--unrestricted",
    "--exclude",
    ".git",
    "--color",
    "never",
    "--strip-cwd-prefix",
];

/// Recursively list files under `root` with `fd`, returning sorted paths
/// relative to `root` (no `./` prefix, hidden and ignored files included,
/// `.git` excluded).
pub fn list_files(root: &Path) -> Result<Vec<String>, String> {
    let output = Command::new("fd")
        .args(FD_FIND_ARGS)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("Failed to run fd: {e}"))?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if err.is_empty() {
            format!("fd exited with status {}", output.status)
        } else {
            format!("fd failed: {err}")
        });
    }
    let mut files: Vec<String> = String::from_utf8_lossy(&output.stdout)
        .lines()
        .filter(|l| !l.is_empty())
        .map(str::to_string)
        .collect();
    files.sort_by(|a, b| {
        a.to_lowercase()
            .cmp(&b.to_lowercase())
            .then_with(|| a.cmp(b))
    });
    files.dedup();
    Ok(files)
}
