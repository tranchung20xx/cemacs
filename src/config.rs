use std::ffi::OsStr;
use std::path::PathBuf;

/// Resolve the cemacs config directory from environment values:
/// `$XDG_CONFIG_HOME/cemacs`, else `%APPDATA%/cemacs` on Windows, else
/// `$HOME/.config/cemacs`.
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

pub fn config_dir() -> Option<PathBuf> {
    config_dir_from(
        std::env::var_os("XDG_CONFIG_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
        std::env::var_os("APPDATA").as_deref(),
    )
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