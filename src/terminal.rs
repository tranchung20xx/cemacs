use std::io::{self, Write};
use std::time::Duration;

use crate::display::{Cell, Color, Frame};
use crate::input::{KeyDecoder, TerminalEvent};
use crate::keys::KeyRecognizer;

pub trait Terminal {
    fn size(&self) -> (u16, u16);
    fn enter(&mut self) -> io::Result<()>;
    fn leave(&mut self) -> io::Result<()>;
    fn suspend(&mut self) -> io::Result<()>;
    fn invalidate(&mut self);
    fn present(&mut self, frame: &Frame) -> io::Result<()>;
    fn poll_events(&mut self, timeout: Duration) -> io::Result<Vec<TerminalEvent>>;
    fn has_pending(&self) -> bool;
}

// ---------------------------------------------------------------------------
// ANSI output backend (pure escape-sequence writer, testable with any Write)
// ---------------------------------------------------------------------------

pub struct AnsiBackend<W: Write> {
    out: W,
    front: Vec<Cell>,
    front_w: u16,
    front_h: u16,
    force_full: bool,
}

impl<W: Write> AnsiBackend<W> {
    pub fn new(out: W) -> Self {
        Self {
            out,
            front: Vec::new(),
            front_w: 0,
            front_h: 0,
            force_full: true,
        }
    }

    pub fn invalidate(&mut self) {
        self.force_full = true;
    }

    pub fn out(&self) -> &W {
        &self.out
    }

    pub fn into_inner(self) -> W {
        self.out
    }

    pub fn write_enter(&mut self) -> io::Result<()> {
        // Alternate screen, enable kitty keyboard protocol flags 1|4
        // (disambiguate escape codes + report alternate keys) and xterm
        // modifyOtherKeys level 2.
        self.out.write_all(b"\x1b[?1049h\x1b[>5u\x1b[>4;2m")?;
        self.out.flush()
    }

    pub fn write_leave(&mut self) -> io::Result<()> {
        // Pop kitty keyboard protocol, reset modifyOtherKeys, reset SGR, show
        // cursor, leave alternate screen.
        self.out
            .write_all(b"\x1b[<u\x1b[>4;0m\x1b[0m\x1b[?25h\x1b[?1049l")?;
        self.out.flush()
    }

    pub fn present(&mut self, frame: &Frame) -> io::Result<()> {
        let width = frame.width;
        let height = frame.height;
        let total = width as usize * height as usize;
        if frame.cells.len() != total
            || self.front_w != width
            || self.front_h != height
            || self.front.len() != total
        {
            self.front = vec![Cell::default(); total];
            self.front_w = width;
            self.front_h = height;
            self.force_full = true;
        }

        // Synchronized update; ignored safely by terminals without DECSET 2026.
        self.out.write_all(b"\x1b[?2026h\x1b[?25l")?;

        let mut cur_fg: Option<Color> = None;
        let mut cur_bg: Option<Color> = None;
        let mut cur_bold = false;
        let mut cur_underline = false;
        let mut last_pos: Option<(u16, u16)> = None;

        for y in 0..height {
            for x in 0..width {
                let idx = y as usize * width as usize + x as usize;
                let cell = frame.cells[idx];
                if cell.width == 0 {
                    continue;
                }
                if !self.force_full && self.front[idx] == cell {
                    continue;
                }
                if last_pos != Some((x, y)) {
                    write!(self.out, "\x1b[{};{}H", y + 1, x + 1)?;
                }
                if cur_bold != cell.bold {
                    if cell.bold {
                        self.out.write_all(b"\x1b[1m")?;
                    } else {
                        self.out.write_all(b"\x1b[22m")?;
                    }
                    cur_bold = cell.bold;
                }
                if cur_underline != cell.underline {
                    if cell.underline {
                        self.out.write_all(b"\x1b[4m")?;
                    } else {
                        self.out.write_all(b"\x1b[24m")?;
                    }
                    cur_underline = cell.underline;
                }
                if cur_fg != Some(cell.fg) {
                    write_color(&mut self.out, cell.fg, true)?;
                    cur_fg = Some(cell.fg);
                }
                if cur_bg != Some(cell.bg) {
                    write_color(&mut self.out, cell.bg, false)?;
                    cur_bg = Some(cell.bg);
                }
                let mut tmp = [0u8; 4];
                self.out.write_all(cell.ch.encode_utf8(&mut tmp).as_bytes())?;
                last_pos = Some((x + cell.width as u16, y));
            }
        }

        self.out.write_all(b"\x1b[0m")?;
        if frame.cursor_visible {
            // The renderer draws the cursor as a themed block cell; keep the
            // hardware cursor hidden so its terminal-dependent color does not
            // override the themed cursor.
            write!(
                self.out,
                "\x1b[{};{}H\x1b[?25l\x1b[?2026l",
                frame.cursor.1 + 1,
                frame.cursor.0 + 1
            )?;
        } else {
            self.out.write_all(b"\x1b[?25l\x1b[?2026l")?;
        }
        self.out.flush()?;

        self.front = frame.cells.clone();
        self.force_full = false;
        Ok(())
    }
}

fn write_color<W: Write>(out: &mut W, color: Color, foreground: bool) -> io::Result<()> {
    match color {
        Color::Rgb { r, g, b } => {
            if foreground {
                write!(out, "\x1b[38;2;{r};{g};{b}m")
            } else {
                write!(out, "\x1b[48;2;{r};{g};{b}m")
            }
        }
        Color::Reset => {
            if foreground {
                out.write_all(b"\x1b[39m")
            } else {
                out.write_all(b"\x1b[49m")
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Platform terminal input / raw mode / size
// ---------------------------------------------------------------------------

#[cfg(unix)]
pub fn terminal_size() -> (u16, u16) {
    unsafe {
        let mut ws: libc::winsize = std::mem::zeroed();
        if libc::ioctl(libc::STDOUT_FILENO, libc::TIOCGWINSZ, &mut ws) == 0
            && ws.ws_col > 0
            && ws.ws_row > 0
        {
            (ws.ws_col, ws.ws_row)
        } else {
            (80, 24)
        }
    }
}

#[cfg(windows)]
pub fn terminal_size() -> (u16, u16) {
    windows::size()
}

#[cfg(not(any(unix, windows)))]
pub fn terminal_size() -> (u16, u16) {
    (80, 24)
}

fn default_recognizer() -> KeyRecognizer {
    match crate::config::keys_config_path() {
        Some(path) => KeyRecognizer::from_config_file(&path),
        None => KeyRecognizer::new(),
    }
}

#[cfg(unix)]
mod unix {
    use super::{KeyDecoder, KeyRecognizer, TerminalEvent, default_recognizer, terminal_size};
    use std::io;
    use std::sync::Once;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;

    static RESIZE_PENDING: AtomicBool = AtomicBool::new(false);
    static SIGWINCH_INSTALLED: Once = Once::new();

    extern "C" fn handle_sigwinch(_: libc::c_int) {
        RESIZE_PENDING.store(true, Ordering::SeqCst);
    }

    fn install_sigwinch_handler() {
        SIGWINCH_INSTALLED.call_once(|| unsafe {
            libc::signal(
                libc::SIGWINCH,
                handle_sigwinch as *const () as libc::sighandler_t,
            );
        });
    }

    pub struct UnixTty {
        orig_termios: Option<libc::termios>,
        decoder: KeyDecoder,
        recognizer: KeyRecognizer,
        last_size: (u16, u16),
    }

    impl UnixTty {
        pub fn new() -> Self {
            Self {
                orig_termios: None,
                decoder: KeyDecoder::new(),
                recognizer: default_recognizer(),
                last_size: terminal_size(),
            }
        }

        pub fn enable_raw(&mut self) -> io::Result<()> {
            install_sigwinch_handler();
            unsafe {
                let mut orig: libc::termios = std::mem::zeroed();
                if libc::tcgetattr(libc::STDIN_FILENO, &mut orig) != 0 {
                    return Err(io::Error::last_os_error());
                }
                let mut raw = orig;
                raw.c_iflag &= !(libc::BRKINT
                    | libc::ICRNL
                    | libc::INPCK
                    | libc::ISTRIP
                    | libc::IXON);
                raw.c_oflag &= !libc::OPOST;
                raw.c_cflag |= libc::CS8;
                raw.c_lflag &= !(libc::ECHO | libc::ICANON | libc::IEXTEN | libc::ISIG);
                raw.c_cc[libc::VMIN as usize] = 0;
                raw.c_cc[libc::VTIME as usize] = 0;
                if libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &raw) != 0 {
                    return Err(io::Error::last_os_error());
                }
                self.orig_termios = Some(orig);
            }
            Ok(())
        }

        pub fn disable_raw(&mut self) {
            if let Some(orig) = self.orig_termios.take() {
                unsafe {
                    libc::tcsetattr(libc::STDIN_FILENO, libc::TCSANOW, &orig);
                }
            }
        }

        pub fn is_raw(&self) -> bool {
            self.orig_termios.is_some()
        }

        pub fn size(&self) -> (u16, u16) {
            terminal_size()
        }

        pub fn has_pending(&self) -> bool {
            self.decoder.has_pending()
        }

        pub fn suspend_raw(&mut self) {
            unsafe {
                libc::raise(libc::SIGTSTP);
            }
        }

        pub fn poll_events(&mut self, timeout: Duration) -> io::Result<Vec<TerminalEvent>> {
            let mut events = Vec::new();
            let check_resize = |events: &mut Vec<TerminalEvent>, last_size: &mut (u16, u16)| {
                if RESIZE_PENDING.swap(false, Ordering::SeqCst) {
                    let sz = terminal_size();
                    *last_size = sz;
                    events.push(TerminalEvent::Resize(sz.0, sz.1));
                }
            };
            check_resize(&mut events, &mut self.last_size);

            let ms = timeout
                .as_millis()
                .min(i32::MAX as u128)
                .try_into()
                .unwrap_or(i32::MAX);
            let mut pfd = libc::pollfd {
                fd: libc::STDIN_FILENO,
                events: libc::POLLIN,
                revents: 0,
            };
            let rc = unsafe { libc::poll(&mut pfd, 1, ms) };
            if rc < 0 {
                let err = io::Error::last_os_error();
                if err.kind() == io::ErrorKind::Interrupted {
                    check_resize(&mut events, &mut self.last_size);
                    return Ok(events);
                }
                return Err(err);
            }
            if rc > 0 && (pfd.revents & libc::POLLIN) != 0 {
                let mut buf = [0u8; 1024];
                let n = unsafe {
                    libc::read(
                        libc::STDIN_FILENO,
                        buf.as_mut_ptr() as *mut libc::c_void,
                        buf.len(),
                    )
                };
                if n > 0 {
                    self.decoder.feed(&buf[..n as usize]);
                    events.extend(self.recognizer.recognize_all(self.decoder.drain()));
                } else if n == 0 {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "stdin closed",
                    ));
                } else {
                    let err = io::Error::last_os_error();
                    if err.kind() != io::ErrorKind::Interrupted {
                        return Err(err);
                    }
                }
            } else if rc > 0
                && (pfd.revents & (libc::POLLHUP | libc::POLLERR | libc::POLLNVAL)) != 0
            {
                return Err(io::Error::new(
                    io::ErrorKind::UnexpectedEof,
                    "stdin closed",
                ));
            } else if rc == 0 && self.decoder.has_pending() {
                events.extend(self.recognizer.recognize_all(self.decoder.flush_timeout()));
            }
            check_resize(&mut events, &mut self.last_size);
            Ok(events)
        }
    }
}

#[cfg(windows)]
mod windows {
    use super::{KeyDecoder, KeyRecognizer, TerminalEvent, default_recognizer};
    use std::ffi::c_void;
    use std::io;
    use std::time::Duration;

    type Handle = *mut c_void;
    type Bool = i32;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Coord {
        x: i16,
        y: i16,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct SmallRect {
        left: i16,
        top: i16,
        right: i16,
        bottom: i16,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct ConsoleScreenBufferInfo {
        size: Coord,
        cursor_position: Coord,
        attributes: u16,
        window: SmallRect,
        maximum_window_size: Coord,
    }

    const STD_INPUT_HANDLE: u32 = -10i32 as u32;
    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;

    const ENABLE_PROCESSED_INPUT: u32 = 0x0001;
    const ENABLE_LINE_INPUT: u32 = 0x0002;
    const ENABLE_ECHO_INPUT: u32 = 0x0004;
    const ENABLE_VIRTUAL_TERMINAL_INPUT: u32 = 0x0200;

    const ENABLE_PROCESSED_OUTPUT: u32 = 0x0001;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

    const WAIT_OBJECT_0: u32 = 0x0000_0000;
    const WAIT_TIMEOUT: u32 = 0x0000_0102;

    // ERROR_BROKEN_PIPE / ERROR_OPERATION_ABORTED / ERROR_INVALID_HANDLE.
    const ERROR_BROKEN_PIPE: i32 = 109;
    const ERROR_OPERATION_ABORTED: i32 = 995;
    const ERROR_INVALID_HANDLE: i32 = 6;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(n_std_handle: u32) -> Handle;
        fn GetConsoleMode(h_console_handle: Handle, lp_mode: *mut u32) -> Bool;
        fn SetConsoleMode(h_console_handle: Handle, dw_mode: u32) -> Bool;
        fn GetConsoleScreenBufferInfo(
            h_console_output: Handle,
            lp_console_screen_buffer_info: *mut ConsoleScreenBufferInfo,
        ) -> Bool;
        fn ReadFile(
            h_file: Handle,
            lp_buffer: *mut c_void,
            n_number_of_bytes_to_read: u32,
            lp_number_of_bytes_read: *mut u32,
            lp_overlapped: *mut c_void,
        ) -> Bool;
        fn WaitForSingleObject(h_handle: Handle, dw_milliseconds: u32) -> u32;
    }

    pub(super) fn size() -> (u16, u16) {
        unsafe {
            let h_out = GetStdHandle(STD_OUTPUT_HANDLE);
            let mut info = ConsoleScreenBufferInfo::default();
            if GetConsoleScreenBufferInfo(h_out, &mut info) != 0 {
                let w = info.window.right - info.window.left + 1;
                let h = info.window.bottom - info.window.top + 1;
                if w > 0 && h > 0 {
                    return (w as u16, h as u16);
                }
            }
        }
        (80, 24)
    }

    pub struct WindowsTty {
        orig_in_mode: Option<u32>,
        orig_out_mode: Option<u32>,
        decoder: KeyDecoder,
        recognizer: KeyRecognizer,
        last_size: (u16, u16),
    }

    impl WindowsTty {
        pub fn new() -> Self {
            Self {
                orig_in_mode: None,
                orig_out_mode: None,
                decoder: KeyDecoder::new(),
                recognizer: default_recognizer(),
                last_size: size(),
            }
        }

        pub fn enable_raw(&mut self) -> io::Result<()> {
            unsafe {
                let h_in = GetStdHandle(STD_INPUT_HANDLE);
                let mut in_mode: u32 = 0;
                if GetConsoleMode(h_in, &mut in_mode) != 0 {
                    let raw_in = (in_mode
                        & !(ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT | ENABLE_PROCESSED_INPUT))
                        | ENABLE_VIRTUAL_TERMINAL_INPUT;
                    if SetConsoleMode(h_in, raw_in) != 0 {
                        self.orig_in_mode = Some(in_mode);
                    }
                }
                let h_out = GetStdHandle(STD_OUTPUT_HANDLE);
                let mut out_mode: u32 = 0;
                if GetConsoleMode(h_out, &mut out_mode) != 0 {
                    let raw_out = out_mode
                        | ENABLE_PROCESSED_OUTPUT
                        | ENABLE_VIRTUAL_TERMINAL_PROCESSING;
                    if SetConsoleMode(h_out, raw_out) != 0 {
                        self.orig_out_mode = Some(out_mode);
                    }
                }
            }
            Ok(())
        }

        pub fn disable_raw(&mut self) {
            unsafe {
                if let Some(orig) = self.orig_in_mode.take() {
                    SetConsoleMode(GetStdHandle(STD_INPUT_HANDLE), orig);
                }
                if let Some(orig) = self.orig_out_mode.take() {
                    SetConsoleMode(GetStdHandle(STD_OUTPUT_HANDLE), orig);
                }
            }
        }

        pub fn is_raw(&self) -> bool {
            self.orig_in_mode.is_some() || self.orig_out_mode.is_some()
        }

        pub fn size(&self) -> (u16, u16) {
            size()
        }

        pub fn has_pending(&self) -> bool {
            self.decoder.has_pending()
        }

        pub fn poll_events(&mut self, timeout: Duration) -> io::Result<Vec<TerminalEvent>> {
            let mut events = Vec::new();
            let check_resize = |events: &mut Vec<TerminalEvent>, last_size: &mut (u16, u16)| {
                let sz = size();
                if sz != *last_size {
                    *last_size = sz;
                    events.push(TerminalEvent::Resize(sz.0, sz.1));
                }
            };

            let ms = timeout.as_millis().min(u32::MAX as u128) as u32;
            let h_in = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
            let wait = unsafe { WaitForSingleObject(h_in, ms) };

            if wait == WAIT_OBJECT_0 {
                let mut buf = [0u8; 2048];
                let mut read: u32 = 0;
                let ok = unsafe {
                    ReadFile(
                        h_in,
                        buf.as_mut_ptr() as *mut c_void,
                        buf.len() as u32,
                        &mut read,
                        std::ptr::null_mut(),
                    )
                };
                if ok != 0 {
                    if read == 0 {
                        return Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "stdin closed",
                        ));
                    }
                    self.decoder.feed(&buf[..read as usize]);
                    events.extend(self.recognizer.recognize_all(self.decoder.drain()));
                } else {
                    let err = io::Error::last_os_error();
                    let code = err.raw_os_error().unwrap_or(0);
                    if code == ERROR_BROKEN_PIPE || code == ERROR_INVALID_HANDLE {
                        return Err(io::Error::new(
                            io::ErrorKind::UnexpectedEof,
                            "stdin closed",
                        ));
                    }
                    if code != ERROR_OPERATION_ABORTED {
                        return Err(err);
                    }
                }
            } else if wait == WAIT_TIMEOUT {
                if self.decoder.has_pending() {
                    events.extend(self.recognizer.recognize_all(self.decoder.flush_timeout()));
                }
            } else {
                let err = io::Error::last_os_error();
                let code = err.raw_os_error().unwrap_or(0);
                if code != ERROR_OPERATION_ABORTED && code != 0 {
                    return Err(err);
                }
            }

            check_resize(&mut events, &mut self.last_size);
            Ok(events)
        }
    }
}

#[cfg(unix)]
pub use unix::UnixTty;
#[cfg(windows)]
pub use windows::WindowsTty;

#[cfg(unix)]
pub type PlatformTty = UnixTty;
#[cfg(windows)]
pub type PlatformTty = WindowsTty;

// ---------------------------------------------------------------------------
// Combined terminal
// ---------------------------------------------------------------------------

pub struct AnsiTerminal<W: Write> {
    backend: AnsiBackend<W>,
    tty: PlatformTty,
}

impl<W: Write> AnsiTerminal<W> {
    pub fn new(out: W) -> Self {
        Self {
            backend: AnsiBackend::new(out),
            tty: PlatformTty::new(),
        }
    }
}

impl<W: Write> Terminal for AnsiTerminal<W> {
    fn size(&self) -> (u16, u16) {
        self.tty.size()
    }

    fn enter(&mut self) -> io::Result<()> {
        self.tty.enable_raw()?;
        self.backend.write_enter()?;
        self.backend.invalidate();
        Ok(())
    }

    fn leave(&mut self) -> io::Result<()> {
        let res = self.backend.write_leave();
        self.tty.disable_raw();
        res
    }

    fn suspend(&mut self) -> io::Result<()> {
        #[cfg(unix)]
        {
            self.backend.write_leave()?;
            self.tty.disable_raw();
            self.tty.suspend_raw();
            self.tty.enable_raw()?;
            self.backend.write_enter()?;
            self.backend.invalidate();
        }
        #[cfg(not(unix))]
        {
            // Windows has no SIGTSTP-style job control; just redraw.
            self.backend.invalidate();
        }
        Ok(())
    }

    fn invalidate(&mut self) {
        self.backend.invalidate();
    }

    fn present(&mut self, frame: &Frame) -> io::Result<()> {
        self.backend.present(frame)
    }

    fn poll_events(&mut self, timeout: Duration) -> io::Result<Vec<TerminalEvent>> {
        self.tty.poll_events(timeout)
    }

    fn has_pending(&self) -> bool {
        self.tty.has_pending()
    }
}

impl<W: Write> Drop for AnsiTerminal<W> {
    fn drop(&mut self) {
        if self.tty.is_raw() {
            let _ = self.backend.write_leave();
            self.tty.disable_raw();
        }
    }
}