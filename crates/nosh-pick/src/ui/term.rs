//! The terminal: raw while the picker is open, and as it was afterwards,
//! whatever ends it.

use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

/// Clicks and the wheel, said with numbers of any size.
const MOUSE_ON: &str = "\x1b[?1000h\x1b[?1006h";
const MOUSE_OFF: &str = "\x1b[?1006l\x1b[?1000l";

pub struct Terminal {
    tty: File,
    before: libc::termios,
    /// Pastes come between marks. The line editor of the shell has it on
    /// already, and wants to find it on.
    paste: bool,
    signals: OwnedFd,
    /// What was typed before this was open.
    pub early: Vec<u8>,
    pub rows: u16,
    pub columns: u16,
}

/// Where the signals are written: they can only do that much.
static PIPE: AtomicI32 = AtomicI32::new(-1);

extern "C" fn on_signal(signal: libc::c_int) {
    let byte = signal as u8;
    // SAFETY: write is safe in a signal handler, and the byte is alive.
    unsafe {
        let errno = *libc::__errno_location();
        libc::write(PIPE.load(Ordering::Relaxed), (&raw const byte).cast(), 1);
        *libc::__errno_location() = errno;
    }
}

const SIGNALS: [libc::c_int; 4] = [libc::SIGWINCH, libc::SIGTERM, libc::SIGHUP, libc::SIGINT];

impl Terminal {
    /// `editing`: a widget of the line editor called us.
    pub fn open(editing: bool) -> io::Result<Self> {
        let tty = File::options()
            .read(true)
            .write(true)
            .custom_flags(libc::O_CLOEXEC | libc::O_NOCTTY)
            .open("/dev/tty")?;
        // SAFETY: all zeros is a termios; it is filled right after.
        let mut before: libc::termios = unsafe { std::mem::zeroed() };
        // SAFETY: an open descriptor and a termios that lives through the call.
        if unsafe { libc::tcgetattr(tty.as_raw_fd(), &raw mut before) } != 0 {
            return Err(io::Error::last_os_error());
        }
        let (read, write) = pipe()?;
        // Kept open for good: a late signal has to have where to write.
        PIPE.store(write.as_raw_fd(), Ordering::Relaxed);
        std::mem::forget(write);
        for signal in SIGNALS {
            // SAFETY: the handler only calls what a handler can.
            unsafe {
                let mut action: libc::sigaction = std::mem::zeroed();
                action.sa_sigaction = on_signal as *const () as usize;
                action.sa_flags = libc::SA_RESTART;
                libc::sigaction(signal, &raw const action, std::ptr::null_mut());
            }
        }
        let mut terminal = Self {
            tty,
            before,
            paste: !editing,
            signals: read,
            early: Vec::new(),
            rows: 24,
            columns: 80,
        };
        terminal.measure();
        terminal.raw()?;
        terminal.early = terminal.waiting();
        let paste = if terminal.paste { "\x1b[?2004h" } else { "" };
        terminal.write(format!("{MOUSE_ON}{paste}").as_bytes())?;
        Ok(terminal)
    }

    /// Until now the terminal gave an Enter as a line feed (and the line editor
    /// of zsh has it give the other as an Enter, too).
    fn waiting(&self) -> Vec<u8> {
        let mut count: libc::c_int = 0;
        // SAFETY: the call writes one integer, which is alive.
        let result = unsafe { libc::ioctl(self.tty.as_raw_fd(), libc::FIONREAD, &raw mut count) };
        let mut bytes = vec![0u8; usize::try_from(count).unwrap_or(0).min(4096)];
        if result != 0 || bytes.is_empty() {
            return Vec::new();
        }
        let read = read_some(self.tty.as_raw_fd(), &mut bytes);
        bytes.truncate(read);
        for byte in &mut bytes {
            *byte = match *byte {
                b'\n' => b'\r',
                b'\r' if !self.paste => b'\n',
                other => other,
            };
        }
        bytes
    }

    fn raw(&self) -> io::Result<()> {
        let mut raw = self.before;
        // SAFETY: only changes the termios it is given.
        unsafe { libc::cfmakeraw(&raw mut raw) };
        raw.c_cc[libc::VMIN] = 1;
        raw.c_cc[libc::VTIME] = 0;
        self.set(&raw)
    }

    fn set(&self, how: &libc::termios) -> io::Result<()> {
        // SAFETY: an open descriptor and a whole termios.
        if unsafe { libc::tcsetattr(self.tty.as_raw_fd(), libc::TCSADRAIN, how) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub fn measure(&mut self) {
        // SAFETY: all zeros is a winsize; the kernel fills it.
        let mut size: libc::winsize = unsafe { std::mem::zeroed() };
        // SAFETY: an open descriptor and a winsize that lives through it.
        let result = unsafe { libc::ioctl(self.tty.as_raw_fd(), libc::TIOCGWINSZ, &raw mut size) };
        if result == 0 && size.ws_row > 0 && size.ws_col > 0 {
            (self.rows, self.columns) = (size.ws_row, size.ws_col);
        }
    }

    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.tty.write_all(bytes)
    }

    pub fn read(&mut self, into: &mut Vec<u8>) -> io::Result<usize> {
        let mut chunk = [0u8; 4096];
        let read = self.tty.read(&mut chunk)?;
        into.extend_from_slice(&chunk[..read]);
        Ok(read)
    }

    pub fn fd(&self) -> RawFd {
        self.tty.as_raw_fd()
    }

    pub fn signals(&self) -> RawFd {
        self.signals.as_raw_fd()
    }

    /// The signals that came.
    pub fn take_signals(&self) -> Vec<i32> {
        let mut chunk = [0u8; 64];
        let read = read_some(self.signals.as_raw_fd(), &mut chunk);
        chunk[..read].iter().map(|b| i32::from(*b)).collect()
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let paste = if self.paste { "\x1b[?2004l" } else { "" };
        let _ = self.write(format!("{MOUSE_OFF}{paste}\x1b[?25h").as_bytes());
        let _ = self.set(&self.before);
    }
}

fn pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut ends = [0; 2];
    // SAFETY: room for the two descriptors the call gives.
    if unsafe { libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC | libc::O_NONBLOCK) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: both are new and nobody else has them.
    unsafe { Ok((OwnedFd::from_raw_fd(ends[0]), OwnedFd::from_raw_fd(ends[1]))) }
}

fn read_some(fd: RawFd, chunk: &mut [u8]) -> usize {
    // SAFETY: the buffer is as long as said.
    let read = unsafe { libc::read(fd, chunk.as_mut_ptr().cast(), chunk.len()) };
    usize::try_from(read).unwrap_or(0)
}

/// Wakes the thread that draws, from any other.
#[derive(Clone)]
pub struct Waker(Arc<Bell>);

struct Bell {
    read: OwnedFd,
    write: OwnedFd,
    rung: AtomicBool,
}

impl Waker {
    pub fn new() -> io::Result<Self> {
        let (read, write) = pipe()?;
        Ok(Self(Arc::new(Bell {
            read,
            write,
            rung: AtomicBool::new(false),
        })))
    }

    pub fn wake(&self) {
        if !self.0.rung.swap(true, Ordering::AcqRel) {
            let byte = 1u8;
            // SAFETY: one byte that is alive, to a descriptor of ours.
            unsafe { libc::write(self.0.write.as_raw_fd(), (&raw const byte).cast(), 1) };
        }
    }

    pub fn fd(&self) -> RawFd {
        self.0.read.as_raw_fd()
    }

    /// Before looking at what there is: whatever comes later rings again.
    pub fn quiet(&self) {
        read_some(self.0.read.as_raw_fd(), &mut [0; 8]);
        self.0.rung.store(false, Ordering::Release);
    }
}

/// Waits until one of them has something; which ones do.
pub fn wait<const N: usize>(fds: [RawFd; N], millis: i32) -> [bool; N] {
    let mut polls = fds.map(|fd| libc::pollfd {
        fd,
        events: libc::POLLIN,
        revents: 0,
    });
    // SAFETY: a list of valid pollfd and how many there are.
    let result = unsafe { libc::poll(polls.as_mut_ptr(), N as libc::nfds_t, millis) };
    if result <= 0 {
        return [false; N];
    }
    polls.map(|p| p.revents != 0)
}
