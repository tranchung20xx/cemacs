use std::io::Write;
use std::process::{Command, Stdio};

/// System clipboard abstraction. `Memory` is used by tests (and can be used
/// as a fallback) so no external clipboard tool is required.
#[derive(Debug)]
pub enum Clipboard {
    System(SystemClipboard),
    Memory(Option<String>),
}

impl Default for Clipboard {
    fn default() -> Self {
        Self::System(SystemClipboard::default())
    }
}

impl Clipboard {
    pub fn memory(content: Option<&str>) -> Self {
        Self::Memory(content.map(str::to_string))
    }

    pub fn copy(&mut self, text: &str) -> bool {
        match self {
            Clipboard::System(sys) => sys.copy(text),
            Clipboard::Memory(slot) => {
                *slot = Some(text.to_string());
                true
            }
        }
    }

    pub fn paste(&mut self) -> Option<String> {
        match self {
            Clipboard::System(sys) => sys.paste(),
            Clipboard::Memory(slot) => slot.clone(),
        }
    }
}

#[derive(Debug, Default)]
pub struct SystemClipboard {
    resolved: bool,
    backend: Option<Backend>,
    candidates: Option<Vec<Backend>>,
}

#[derive(Debug, Clone, Copy)]
struct Backend {
    copy_prog: &'static str,
    copy_args: &'static [&'static str],
    paste_prog: &'static str,
    paste_args: &'static [&'static str],
}

fn backends() -> Vec<Backend> {
    let mut list = Vec::new();

    #[cfg(target_os = "macos")]
    {
        list.push(Backend {
            copy_prog: "pbcopy",
            copy_args: &[],
            paste_prog: "pbpaste",
            paste_args: &[],
        });
    }

    #[cfg(windows)]
    {
        list.push(Backend {
            copy_prog: "clip",
            copy_args: &[],
            paste_prog: "powershell",
            paste_args: &["-NoProfile", "-Command", "Get-Clipboard", "-Raw"],
        });
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let wayland = std::env::var("WAYLAND_DISPLAY").is_ok_and(|v| !v.is_empty());
        if wayland {
            list.push(Backend {
                copy_prog: "wl-copy",
                copy_args: &[],
                paste_prog: "wl-paste",
                paste_args: &["--no-newline"],
            });
        }
        let x11 = std::env::var("DISPLAY").is_ok_and(|v| !v.is_empty());
        if x11 || !wayland {
            list.push(Backend {
                copy_prog: "xclip",
                copy_args: &["-selection", "clipboard", "-i"],
                paste_prog: "xclip",
                paste_args: &["-selection", "clipboard", "-o"],
            });
            list.push(Backend {
                copy_prog: "xsel",
                copy_args: &["--clipboard", "--input"],
                paste_prog: "xsel",
                paste_args: &["--clipboard", "--output"],
            });
        }
    }

    list
}

impl SystemClipboard {
    fn candidate_list(&self) -> Vec<Backend> {
        self.candidates.clone().unwrap_or_else(backends)
    }

    fn try_copy(b: Backend, text: &str) -> bool {
        let Ok(mut child) = Command::new(b.copy_prog)
            .args(b.copy_args)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        else {
            return false;
        };
        if let Some(mut stdin) = child.stdin.take()
            && stdin.write_all(text.as_bytes()).is_err()
        {
            let _ = child.kill();
            let _ = child.wait();
            return false;
        }
        matches!(child.wait(), Ok(status) if status.success())
    }

    fn try_paste(b: Backend) -> Option<String> {
        let Ok(output) = Command::new(b.paste_prog)
            .args(b.paste_args)
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
        else {
            return None;
        };
        if output.status.success()
            && let Ok(text) = String::from_utf8(output.stdout)
        {
            return Some(text);
        }
        None
    }

    /// Resolve the backend once: use the cached working backend, or probe the
    /// candidate list on first use and cache the result (including "none").
    pub fn copy(&mut self, text: &str) -> bool {
        if self.resolved {
            return self
                .backend
                .is_some_and(|b| Self::try_copy(b, text));
        }
        for b in self.candidate_list() {
            if Self::try_copy(b, text) {
                self.backend = Some(b);
                self.resolved = true;
                return true;
            }
        }
        self.backend = None;
        self.resolved = true;
        false
    }

    pub fn paste(&mut self) -> Option<String> {
        if self.resolved {
            return self.backend.and_then(Self::try_paste);
        }
        for b in self.candidate_list() {
            if let Some(text) = Self::try_paste(b) {
                self.backend = Some(b);
                self.resolved = true;
                return Some(text);
            }
        }
        self.backend = None;
        self.resolved = true;
        None
    }

    #[cfg(test)]
    fn with_backends(candidates: Vec<Backend>) -> Self {
        Self {
            resolved: false,
            backend: None,
            candidates: Some(candidates),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_backend_is_cached_and_falls_back_immediately() {
        let mut sys = SystemClipboard::with_backends(Vec::new());
        assert!(!sys.copy("text"));
        assert!(sys.resolved);
        assert!(sys.backend.is_none());
        assert!(!sys.copy("text"));
        assert_eq!(sys.paste(), None);
    }

    #[test]
    fn cached_backend_is_reused() {
        let ok = Backend {
            copy_prog: "true",
            copy_args: &[],
            paste_prog: "printf",
            paste_args: &["cached"],
        };
        let mut sys = SystemClipboard::with_backends(vec![ok]);
        assert!(sys.copy("text"));
        assert!(sys.resolved);
        assert_eq!(sys.paste().as_deref(), Some("cached"));
    }
}