use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use directories::ProjectDirs;

fn project_dirs() -> Option<ProjectDirs> {
    ProjectDirs::from("", "", "cemacs")
}

/// Resolve the cemacs config directory from explicit environment values:
/// `$XDG_CONFIG_HOME/cemacs`, else `%APPDATA%/cemacs` on Windows, else
/// `$HOME/.config/cemacs`.
///
/// Runtime path resolution uses `directories::ProjectDirs`; this pure helper
/// remains for deterministic tests and `history_file_path_from` callers.
pub fn config_dir_from(
    xdg_config_home: Option<&OsStr>,
    home: Option<&OsStr>,
    appdata: Option<&OsStr>,
) -> Option<PathBuf> {
    if let Some(xdg) = xdg_config_home.filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join("cemacs"));
    }
    #[cfg(windows)]
    if let Some(app) = appdata.filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(app).join("cemacs"));
    }
    let _ = appdata;
    if let Some(home) = home.filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(home).join(".config").join("cemacs"));
    }
    None
}

/// OS-standard config directory: `$XDG_CONFIG_HOME/cemacs` or
/// `$HOME/.config/cemacs` on Linux; `Library/Application Support/cemacs` on
/// macOS; `%APPDATA%/cemacs/config` on Windows.
pub fn config_dir() -> Option<PathBuf> {
    project_dirs().map(|d| d.config_dir().to_path_buf())
}

/// Cache directory for temporary/derived data: `$XDG_CACHE_HOME/cemacs` or
/// `$HOME/.cache/cemacs` on Linux.
pub fn cache_dir() -> Option<PathBuf> {
    project_dirs().map(|d| d.cache_dir().to_path_buf())
}

/// State directory for future lock/temp files: `$XDG_STATE_HOME/cemacs` or
/// `$HOME/.local/state/cemacs` on Linux, falling back to [`cache_dir`] where
/// the platform has no state directory.
pub fn state_dir() -> Option<PathBuf> {
    let dirs = project_dirs()?;
    Some(
        dirs.state_dir()
            .map(Path::to_path_buf)
            .unwrap_or_else(|| dirs.cache_dir().to_path_buf()),
    )
}

/// Data directory: `$XDG_DATA_HOME/cemacs` or `$HOME/.local/share/cemacs`
/// on Linux. Dired's freedesktop trash keeps using `$XDG_DATA_HOME/Trash`.
pub fn data_dir() -> Option<PathBuf> {
    project_dirs().map(|d| d.data_dir().to_path_buf())
}

pub fn config_file(name: &str) -> Option<PathBuf> {
    config_dir().map(|d| d.join(name))
}

pub fn history_file_path() -> Option<PathBuf> {
    config_file("history")
}

pub fn keys_config_path() -> Option<PathBuf> {
    config_file("keys.conf")
}

pub fn snippets_file_path() -> Option<PathBuf> {
    config_file("snippets")
}
