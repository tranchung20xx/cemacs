use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

const PROJECT_PATH: &str = "cemacs";

#[derive(Debug, Clone, PartialEq, Eq)]
struct PlatformDirs {
    config: PathBuf,
    cache: PathBuf,
    state: Option<PathBuf>,
    data: PathBuf,
}

/// Resolve the cemacs config directory from explicit environment values:
/// `$XDG_CONFIG_HOME/cemacs`, else `%APPDATA%/cemacs` on Windows, else
/// `$HOME/.config/cemacs`.
///
/// Kept as a pure helper for deterministic tests and
/// `history_file_path_from` callers; runtime path resolution mirrors the
/// platform-standard locations without an external crate.
pub fn config_dir_from(
    xdg_config_home: Option<&OsStr>,
    home: Option<&OsStr>,
    appdata: Option<&OsStr>,
) -> Option<PathBuf> {
    if let Some(xdg) = xdg_config_home.filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(xdg).join(PROJECT_PATH));
    }
    #[cfg(windows)]
    if let Some(app) = appdata.filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(app).join(PROJECT_PATH));
    }
    let _ = appdata;
    if let Some(home) = home.filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(home).join(".config").join(PROJECT_PATH));
    }
    None
}

fn nonempty(value: Option<OsString>) -> Option<PathBuf> {
    value.filter(|v| !v.is_empty()).map(PathBuf::from)
}

fn absolute_env(name: &str) -> Option<PathBuf> {
    nonempty(std::env::var_os(name)).filter(|p| p.is_absolute())
}

fn env_dirs() -> Option<PlatformDirs> {
    resolve_dirs(
        nonempty(std::env::var_os("HOME")),
        absolute_env("XDG_CONFIG_HOME"),
        absolute_env("XDG_CACHE_HOME"),
        absolute_env("XDG_STATE_HOME"),
        absolute_env("XDG_DATA_HOME"),
        nonempty(std::env::var_os("APPDATA")),
        nonempty(std::env::var_os("LOCALAPPDATA")),
    )
}

#[cfg(not(any(target_os = "macos", target_os = "ios", windows)))]
fn resolve_dirs(
    home: Option<PathBuf>,
    xdg_config: Option<PathBuf>,
    xdg_cache: Option<PathBuf>,
    xdg_state: Option<PathBuf>,
    xdg_data: Option<PathBuf>,
    _appdata: Option<PathBuf>,
    _local_appdata: Option<PathBuf>,
) -> Option<PlatformDirs> {
    let home = home?;
    let config = xdg_config
        .unwrap_or_else(|| home.join(".config"))
        .join(PROJECT_PATH);
    let cache = xdg_cache
        .unwrap_or_else(|| home.join(".cache"))
        .join(PROJECT_PATH);
    let state = xdg_state
        .unwrap_or_else(|| home.join(".local").join("state"))
        .join(PROJECT_PATH);
    let data = xdg_data
        .unwrap_or_else(|| home.join(".local").join("share"))
        .join(PROJECT_PATH);
    Some(PlatformDirs {
        config,
        cache,
        state: Some(state),
        data,
    })
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn resolve_dirs(
    home: Option<PathBuf>,
    _xdg_config: Option<PathBuf>,
    _xdg_cache: Option<PathBuf>,
    _xdg_state: Option<PathBuf>,
    _xdg_data: Option<PathBuf>,
    _appdata: Option<PathBuf>,
    _local_appdata: Option<PathBuf>,
) -> Option<PlatformDirs> {
    let home = home?;
    let config = home
        .join("Library")
        .join("Application Support")
        .join(PROJECT_PATH);
    let cache = home.join("Library").join("Caches").join(PROJECT_PATH);
    Some(PlatformDirs {
        data: config.clone(),
        config,
        cache,
        state: None,
    })
}

#[cfg(windows)]
fn resolve_dirs(
    _home: Option<PathBuf>,
    _xdg_config: Option<PathBuf>,
    _xdg_cache: Option<PathBuf>,
    _xdg_state: Option<PathBuf>,
    _xdg_data: Option<PathBuf>,
    appdata: Option<PathBuf>,
    local_appdata: Option<PathBuf>,
) -> Option<PlatformDirs> {
    let appdata = appdata?;
    let local = local_appdata.unwrap_or_else(|| appdata.clone());
    Some(PlatformDirs {
        config: appdata.join(PROJECT_PATH).join("config"),
        cache: local.join(PROJECT_PATH).join("cache"),
        state: None,
        data: appdata.join(PROJECT_PATH).join("data"),
    })
}

/// OS-standard config directory: `$XDG_CONFIG_HOME/cemacs` or
/// `$HOME/.config/cemacs` on Linux; `Library/Application Support/cemacs` on
/// macOS; `%APPDATA%/cemacs/config` on Windows.
pub fn config_dir() -> Option<PathBuf> {
    env_dirs().map(|d| d.config)
}

/// Cache directory for temporary/derived data: `$XDG_CACHE_HOME/cemacs` or
/// `$HOME/.cache/cemacs` on Linux.
pub fn cache_dir() -> Option<PathBuf> {
    env_dirs().map(|d| d.cache)
}

/// State directory for future lock/temp files: `$XDG_STATE_HOME/cemacs` or
/// `$HOME/.local/state/cemacs` on Linux, falling back to [`cache_dir`] where
/// the platform has no state directory.
pub fn state_dir() -> Option<PathBuf> {
    env_dirs().map(|d| d.state.unwrap_or_else(|| d.cache.clone()))
}

/// Data directory: `$XDG_DATA_HOME/cemacs` or `$HOME/.local/share/cemacs`
/// on Linux. Dired's freedesktop trash keeps using `$XDG_DATA_HOME/Trash`.
pub fn data_dir() -> Option<PathBuf> {
    env_dirs().map(|d| d.data)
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
