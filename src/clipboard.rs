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
        Self::System(SystemClipboard)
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
pub struct SystemClipboard;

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
    pub fn copy(&mut self, text: &str) -> bool {
        for b in backends() {
            let Ok(mut child) = Command::new(b.copy_prog)
                .args(b.copy_args)
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
            else {
                continue;
            };
            if let Some(mut stdin) = child.stdin.take()
                && stdin.write_all(text.as_bytes()).is_err()
            {
                let _ = child.kill();
                let _ = child.wait();
                continue;
            }
            if matches!(child.wait(), Ok(status) if status.success()) {
                return true;
            }
        }
        false
    }

    pub fn paste(&mut self) -> Option<String> {
        for b in backends() {
            let Ok(output) = Command::new(b.paste_prog)
                .args(b.paste_args)
                .stdin(Stdio::null())
                .stderr(Stdio::null())
                .output()
            else {
                continue;
            };
            if output.status.success()
                && let Ok(text) = String::from_utf8(output.stdout)
            {
                return Some(text);
            }
        }
        None
    }
}