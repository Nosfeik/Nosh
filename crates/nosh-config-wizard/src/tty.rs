//! The terminal: borrowed, and given back as it was.

use crate::REST;
use nosh_config::Mode;
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::time::{Duration, Instant};

pub enum Event {
    Keys(Vec<u8>),
    /// The window has another size.
    Resized,
    /// Somebody wants this to end: a signal, or the terminal is gone.
    Quit,
}

pub struct Tty {
    file: File,
    before: libc::termios,
    /// The signals, as something to read: nothing has to be done inside of a
    /// handler, and the terminal is always given back.
    signals: Option<OwnedFd>,
    mask: libc::sigset_t,
    /// The other screen is on.
    screen: bool,
}

const SIGNALS: [i32; 5] = [
    libc::SIGINT,
    libc::SIGTERM,
    libc::SIGHUP,
    libc::SIGQUIT,
    libc::SIGWINCH,
];

impl Tty {
    /// The terminal of this process, whatever its input and output are, with
    /// its keys as they come.
    pub fn open() -> Option<Self> {
        let file = File::options()
            .read(true)
            .write(true)
            .open("/dev/tty")
            .ok()?;
        let fd = file.as_raw_fd();
        // SAFETY: plain structures that these calls fill.
        let (before, signals, mask) = unsafe {
            // In the background, to change it would only stop this process.
            if libc::tcgetpgrp(fd) != libc::getpgrp() {
                return None;
            }
            let mut before: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(fd, &raw mut before) != 0 {
                return None;
            }
            let mut set: libc::sigset_t = std::mem::zeroed();
            let mut mask: libc::sigset_t = std::mem::zeroed();
            libc::sigemptyset(&raw mut set);
            for signal in SIGNALS {
                libc::sigaddset(&raw mut set, signal);
            }
            libc::pthread_sigmask(libc::SIG_BLOCK, &raw const set, &raw mut mask);
            let signals = libc::signalfd(-1, &raw const set, libc::SFD_CLOEXEC);
            let mut raw = before;
            libc::cfmakeraw(&raw mut raw);
            libc::tcsetattr(fd, libc::TCSADRAIN, &raw const raw);
            let signals = (signals >= 0).then(|| OwnedFd::from_raw_fd(signals));
            (before, signals, mask)
        };
        Some(Self {
            file,
            before,
            signals,
            mask,
            screen: false,
        })
    }

    /// The other screen, without a cursor. A row that is too long is cut.
    pub fn screen(&mut self) {
        self.screen = true;
        self.write("\x1b[?1049h\x1b[?25l\x1b[?7l");
    }

    pub fn write(&mut self, text: &str) {
        let _ = self.file.write_all(text.as_bytes());
        let _ = self.file.flush();
    }

    pub fn show(&mut self, rows: &[String]) {
        // All at once, for the terminals that know how.
        let mut out = String::from("\x1b[?2026h\x1b[H");
        for (n, row) in rows.iter().enumerate() {
            if n > 0 {
                out.push_str("\r\n");
            }
            out.push_str(row);
            out.push_str("\x1b[0m\x1b[K");
        }
        out.push_str("\x1b[J\x1b[?2026l");
        self.write(&out);
    }

    /// Columns and rows.
    pub fn size(&self) -> (usize, usize) {
        // SAFETY: the structure is ours and the call fills it.
        let size = unsafe {
            let mut size: libc::winsize = std::mem::zeroed();
            libc::ioctl(self.file.as_raw_fd(), libc::TIOCGWINSZ, &raw mut size);
            size
        };
        let or = |n: u16, own: usize| if n == 0 { own } else { usize::from(n) };
        (or(size.ws_col, 80), or(size.ws_row, 24))
    }

    /// Asks the terminal for its background.
    pub fn background(&mut self) -> Option<Mode> {
        background(&self.ask("\x1b]11;?\x1b\\")?)
    }

    /// Everything a terminal can say of itself: its background, its name, and
    /// how many cells an arrow of three bytes takes.
    pub fn answers(&mut self) -> Answers {
        let text = self.ask("\x1b]11;?\x1b\\\x1b[>0q\r❯\x1b[6n");
        self.write("\r\x1b[K");
        text.map_or_else(Answers::default, |text| Answers::read(&text))
    }

    /// Asks something, and after it something every terminal answers: so
    /// nothing is waited for in vain, nor left to be read by the shell.
    fn ask(&mut self, what: &str) -> Option<String> {
        self.write(&format!("{what}\x1b[c"));
        let limit = Instant::now() + Duration::from_secs(1);
        let mut answer = Vec::new();
        loop {
            let left = limit.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return None;
            }
            match self.event(Some(left)) {
                Event::Keys(bytes) => answer.extend(bytes),
                Event::Quit => return None,
                Event::Resized => {}
            }
            let text = String::from_utf8_lossy(&answer);
            let last = text.rsplit("\x1b[?").next().unwrap_or_default();
            if text.contains("\x1b[?") && last.contains('c') {
                return Some(text.into_owned());
            }
        }
    }

    /// Waits for something to happen. Without keys in the time given, no
    /// keys.
    pub fn event(&mut self, wait: Option<Duration>) -> Event {
        let mut bytes = Vec::new();
        let mut wait = wait;
        loop {
            let signals = self.signals.as_ref().map_or(-1, AsRawFd::as_raw_fd);
            let mut fds = [self.file.as_raw_fd(), signals].map(|fd| libc::pollfd {
                fd,
                events: libc::POLLIN,
                revents: 0,
            });
            let time = wait.map_or(-1, |w| w.as_millis().min(60_000) as i32);
            // SAFETY: two valid entries.
            let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, time) };
            if ready <= 0 {
                return Event::Keys(bytes);
            }
            if fds[1].revents != 0 {
                return self.signal();
            }
            let mut chunk = [0u8; 256];
            match self.file.read(&mut chunk) {
                Ok(read) if read > 0 => bytes.extend(&chunk[..read]),
                _ => return Event::Quit,
            }
            // An escape alone: the key, or the start of another one.
            if bytes.last() == Some(&0x1b) {
                wait = Some(REST);
                continue;
            }
            return Event::Keys(bytes);
        }
    }

    fn signal(&self) -> Event {
        let Some(signals) = &self.signals else {
            return Event::Quit;
        };
        // SAFETY: the structure is ours, and as long as said.
        let signal = unsafe {
            let mut info: libc::signalfd_siginfo = std::mem::zeroed();
            let size = std::mem::size_of::<libc::signalfd_siginfo>();
            libc::read(signals.as_raw_fd(), (&raw mut info).cast(), size);
            info.ssi_signo as i32
        };
        if signal == libc::SIGWINCH {
            Event::Resized
        } else {
            Event::Quit
        }
    }
}

impl Drop for Tty {
    fn drop(&mut self) {
        if self.screen {
            self.write("\x1b[0m\x1b[?7h\x1b[?25h\x1b[?1049l");
        }
        // SAFETY: what was there before, put back.
        unsafe {
            let fd = self.file.as_raw_fd();
            libc::tcsetattr(fd, libc::TCSADRAIN, &raw const self.before);
            libc::pthread_sigmask(
                libc::SIG_SETMASK,
                &raw const self.mask,
                std::ptr::null_mut(),
            );
        }
    }
}

/// What a terminal has said of itself; nothing, where it said nothing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Answers {
    pub background: Option<Mode>,
    /// It has the drawings of a Nerd Font inside, whatever the font is.
    pub drawings: bool,
    /// Whether it understands more than the letters of ASCII.
    pub utf8: Option<bool>,
}

impl Answers {
    fn read(text: &str) -> Self {
        // `CSI row ; column R`, after a sign one cell wide.
        let column = text.split("\x1b[").find_map(|part| {
            let (place, _) = part.split_once('R')?;
            place.split_once(';')?.1.parse::<u32>().ok()
        });
        Self {
            background: background(text),
            drawings: text
                .split("\x1bP>|")
                .nth(1)
                .is_some_and(|name| has_drawings(name.split('\x1b').next().unwrap_or_default())),
            utf8: match column {
                Some(2) => Some(true),
                Some(3..) => Some(false),
                _ => None,
            },
        }
    }
}

fn background(text: &str) -> Option<Mode> {
    let color = text.split("]11;").nth(1)?;
    Mode::of_background(color.split(['\x07', '\x1b']).next()?)
}

/// The terminals that draw them by themselves: kitty since 0.36, `WezTerm` and
/// Ghostty.
fn has_drawings(name: &str) -> bool {
    let name = name.to_lowercase();
    if let Some(version) = name.strip_prefix("kitty(") {
        let mut numbers = version
            .split(|c: char| !c.is_ascii_digit())
            .map(|n| n.parse::<u32>().unwrap_or(0));
        let (major, minor) = (numbers.next().unwrap_or(0), numbers.next().unwrap_or(0));
        return (major, minor) >= (0, 36);
    }
    name.starts_with("wezterm") || name.starts_with("ghostty")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_each_terminal_says() {
        let kitty = "\x1b]11;rgb:1616/1818/1d1d\x1b\\\x1bP>|kitty(0.51.1)\x1b\\\x1b[1;2R\x1b[?62;c";
        assert_eq!(
            Answers::read(kitty),
            Answers {
                background: Some(Mode::Dark),
                drawings: true,
                utf8: Some(true),
            }
        );
        let old = Answers::read("\x1bP>|kitty(0.35.2)\x1b\\\x1b[24;4R\x1b[?6c");
        assert_eq!((old.drawings, old.utf8), (false, Some(false)));
        assert!(!Answers::read("\x1bP>|tmux 3.5a\x1b\\\x1b[?1;2c").drawings);
        assert_eq!(Answers::read("\x1b[?6c"), Answers::default());
    }
}
