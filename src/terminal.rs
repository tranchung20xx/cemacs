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

        self.front.clone_from(&frame.cells);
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
    match rustix::termios::tcgetwinsize(rustix::stdio::stdout()) {
        Ok(ws) if ws.ws_col > 0 && ws.ws_row > 0 => (ws.ws_col, ws.ws_row),
        _ => (80, 24),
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
    use rustix::event::{PollFd, PollFlags, Timespec, poll};
    use rustix::io::Errno;
    use rustix::stdio::stdin;
    use rustix::termios::{
        OptionalActions, SpecialCodeIndex, Termios, tcgetattr, tcsetattr,
    };
    use signal_hook::consts::signal::{SIGTSTP, SIGWINCH};
    use std::io;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, OnceLock};
    use std::time::Duration;

    static RESIZE_PENDING: OnceLock<Arc<AtomicBool>> = OnceLock::new();
    static SIGWINCH_REGISTERED: OnceLock<Result<(), i32>> = OnceLock::new();

    fn resize_flag() -> io::Result<&'static Arc<AtomicBool>> {
        let flag = RESIZE_PENDING.get_or_init(|| Arc::new(AtomicBool::new(false)));
        let registered = SIGWINCH_REGISTERED.get_or_init(|| {
            signal_hook::flag::register(SIGWINCH, Arc::clone(flag))
                .map(|_| ())
                .map_err(|e| e.raw_os_error().unwrap_or(0))
        });
        match registered {
            Ok(()) => Ok(flag),
            Err(code) => Err(io::Error::new(
                io::ErrorKind::Other,
                format!("failed to register SIGWINCH handler: os error {code}"),
            )),
        }
    }

    fn take_resize_pending() -> bool {
        RESIZE_PENDING
            .get()
            .is_some_and(|flag| flag.swap(false, Ordering::SeqCst))
    }

    fn duration_to_timespec(timeout: Duration) -> Timespec {
        Timespec {
            tv_sec: timeout.as_secs().min(i64::MAX as u64) as _,
            tv_nsec: timeout.subsec_nanos() as _,
        }
    }

    pub struct UnixTty {
        orig_termios: Option<Termios>,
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
            resize_flag()?;
            let stdin = stdin();
            let orig = tcgetattr(stdin)?;
            let mut raw = orig.clone();
            raw.make_raw();
            // Keep reads non-blocking even if poll reports a stale readiness;
            // cfmakeraw sets VMIN to 1.
            raw.special_codes[SpecialCodeIndex::VMIN] = 0;
            raw.special_codes[SpecialCodeIndex::VTIME] = 0;
            tcsetattr(stdin, OptionalActions::Now, &raw)?;
            self.orig_termios = Some(orig);
            Ok(())
        }

        pub fn disable_raw(&mut self) {
            if let Some(orig) = self.orig_termios.take() {
                let _ = tcsetattr(stdin(), OptionalActions::Now, &orig);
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
            let _ = signal_hook::low_level::raise(SIGTSTP);
        }

        pub fn poll_events(&mut self, timeout: Duration) -> io::Result<Vec<TerminalEvent>> {
            let mut events = Vec::new();
            let check_resize = |events: &mut Vec<TerminalEvent>, last_size: &mut (u16, u16)| {
                if take_resize_pending() {
                    let sz = terminal_size();
                    *last_size = sz;
                    events.push(TerminalEvent::Resize(sz.0, sz.1));
                }
            };
            check_resize(&mut events, &mut self.last_size);

            let stdin = stdin();
            let mut fds = [PollFd::new(&stdin, PollFlags::IN)];
            let ts = duration_to_timespec(timeout);
            let ready = match poll(&mut fds, Some(&ts)) {
                Ok(n) => n,
                Err(Errno::INTR) => {
                    check_resize(&mut events, &mut self.last_size);
                    return Ok(events);
                }
                Err(e) => return Err(io::Error::from(e)),
            };

            if ready > 0 {
                let revents = fds[0].revents();
                if revents.contains(PollFlags::IN) {
                    let mut buf = [0u8; 1024];
                    match rustix::io::read(stdin, &mut buf) {
                        Ok(n) if n > 0 => {
                            self.decoder.feed(&buf[..n]);
                            events.extend(self.recognizer.recognize_all(self.decoder.drain()));
                        }
                        Ok(_) => {
                            return Err(io::Error::new(
                                io::ErrorKind::UnexpectedEof,
                                "stdin closed",
                            ));
                        }
                        Err(Errno::INTR) => {}
                        Err(e) => return Err(io::Error::from(e)),
                    }
                } else if revents.intersects(PollFlags::HUP | PollFlags::ERR | PollFlags::NVAL)
                {
                    return Err(io::Error::new(
                        io::ErrorKind::UnexpectedEof,
                        "stdin closed",
                    ));
                }
            } else if self.decoder.has_pending() {
                events.extend(self.recognizer.recognize_all(self.decoder.flush_timeout()));
            }
            check_resize(&mut events, &mut self.last_size);
            Ok(events)
        }
    }

    #[cfg(test)]
    mod tests {
        use super::duration_to_timespec;
        use std::time::Duration;

        #[test]
        fn duration_to_timespec_splits_seconds_and_nanos() {
            let ts = duration_to_timespec(Duration::from_millis(1250));
            assert_eq!(ts.tv_sec, 1);
            assert_eq!(ts.tv_nsec as i64, 250_000_000);
            let zero = duration_to_timespec(Duration::ZERO);
            assert_eq!(zero.tv_sec, 0);
            assert_eq!(zero.tv_nsec as i64, 0);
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