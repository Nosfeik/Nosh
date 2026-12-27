//! The terminal of a shell as a program finds it, seen from this side: nothing
//! has to be run in it to know.

use crate::shell::children;
use crate::{Pty, Shell};
use std::io;

/// What a terminal does with what is typed and written, as `stty` would say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Modes {
    pub flags: [libc::tcflag_t; 4],
    pub keys: [libc::cc_t; libc::NCCS],
}

impl Modes {
    /// Lines are edited and shown by the terminal itself, and Ctrl+C is a
    /// signal: what a program finds when it starts.
    pub fn usual(&self) -> bool {
        let wanted = libc::ICANON | libc::ECHO | libc::ISIG;
        self.flags[3] & wanted == wanted
    }
}

impl Pty {
    /// Seen from this side: nothing has to be run in it.
    pub fn modes(&self) -> io::Result<Modes> {
        // SAFETY: the structure is ours, and the call fills it.
        unsafe {
            let mut all: libc::termios = std::mem::zeroed();
            if libc::tcgetattr(self.master(), &raw mut all) != 0 {
                return Err(io::Error::last_os_error());
            }
            Ok(Modes {
                flags: [all.c_iflag, all.c_oflag, all.c_cflag, all.c_lflag],
                keys: all.c_cc,
            })
        }
    }
}

impl Shell {
    /// How the terminal is while a command runs. The command is a builtin
    /// that only waits.
    pub fn modes(&mut self) -> io::Result<Modes> {
        self.type_text("zmodload zsh/zselect; zselect -t 40");
        self.send(b"\r");
        std::thread::sleep(std::time::Duration::from_millis(200));
        let modes = self.pty().modes();
        self.quiet(std::time::Duration::from_millis(350));
        modes
    }

    /// The program it is running now, by a word of its command line.
    pub fn running(&self, word: &str) -> Option<i32> {
        children(self.pid()).into_iter().find(|child: &i32| {
            let line = std::fs::read(format!("/proc/{child}/cmdline")).unwrap_or_default();
            line.split(|b| *b == 0).any(|w| w == word.as_bytes())
        })
    }
}
