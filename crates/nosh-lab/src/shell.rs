//! A shell one can type in and look at.

use crate::{Home, Pty};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const ROWS: u16 = 30;
pub const COLUMNS: u16 = 160;

/// How a character looks on the screen.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Style {
    /// `#rrggbb`, a number of the palette, or empty.
    pub fg: String,
    pub bg: String,
    pub bold: bool,
    pub underline: bool,
    pub inverse: bool,
}

pub struct Shell {
    pty: Pty,
    /// The folder of its home.
    home: PathBuf,
    terminal: vt100::Parser,
    /// Everything the shell has written, as it was.
    pub raw: Vec<u8>,
    /// See [`Home::background`]. It can change while the shell is open.
    pub background: Option<String>,
}

impl Shell {
    /// Starts one and waits for its first prompt.
    pub fn start(home: &Home) -> io::Result<Self> {
        Self::sized(home, ROWS, COLUMNS)
    }

    pub fn sized(home: &Home, rows: u16, columns: u16) -> io::Result<Self> {
        let mut shell = Self {
            pty: Pty::spawn(home.command()?, rows, columns)?,
            home: home.path().to_owned(),
            terminal: vt100::Parser::new(rows, columns, 0),
            raw: Vec::new(),
            background: home.background.clone(),
        };
        let limit = Instant::now() + Duration::from_secs(20);
        while shell.text().trim().is_empty() && Instant::now() < limit {
            shell.read(Duration::from_millis(20));
        }
        shell.quiet(Duration::from_millis(150));
        Ok(shell)
    }

    /// How long a new shell takes to show `sign`.
    pub fn first_prompt(home: &Home, sign: &str) -> io::Result<Duration> {
        let start = Instant::now();
        let mut shell = Self {
            pty: Pty::spawn(home.command()?, ROWS, COLUMNS)?,
            home: home.path().to_owned(),
            terminal: vt100::Parser::new(ROWS, COLUMNS, 0),
            raw: Vec::new(),
            background: home.background.clone(),
        };
        shell.until(20, |s| String::from_utf8_lossy(&s.raw).contains(sign));
        let took = start.elapsed();
        shell.quiet(Duration::from_millis(100));
        Ok(took)
    }

    pub(crate) fn pty(&self) -> &Pty {
        &self.pty
    }

    pub fn pid(&self) -> i32 {
        self.pty.pid()
    }

    pub fn send(&mut self, bytes: &[u8]) {
        let _ = self.pty.write(bytes);
    }

    /// Types, a key at a time, each one waited for.
    pub fn type_text(&mut self, text: &str) {
        let mut rest = text;
        while !rest.is_empty() {
            // An arrow and the like are several letters and one key: apart, the
            // first one would be Escape.
            let end = match rest.strip_prefix("\x1b[") {
                Some(more) => more.find(|c| ('@'..='~').contains(&c)).map(|at| at + 3),
                None => rest.chars().next().map(char::len_utf8),
            };
            let (key, after) = rest.split_at(end.unwrap_or(rest.len()));
            self.send(key.as_bytes());
            // Nearly every key writes something, and the kernel can take its
            // time to hand the last one over.
            let patience = if after.is_empty() { 200 } else { 5 };
            self.read(Duration::from_millis(patience));
            rest = after;
        }
        self.settle();
    }

    /// Pastes: all of it at once, between the marks of a paste.
    pub fn paste(&mut self, text: &str) {
        self.send(format!("\x1b[200~{text}\x1b[201~").as_bytes());
        self.settle();
    }

    /// Enter, and until the next prompt.
    pub fn enter(&mut self) {
        self.send(b"\r");
        self.quiet(Duration::from_millis(120));
    }

    /// Runs a command on a clean line and gives what it wrote.
    pub fn run(&mut self, command: &str) -> String {
        self.send(b"\x15");
        self.settle();
        let (start, end) = ('\u{2}', '\u{1}');
        let before = self.raw.len();
        self.paste(&format!("printf '\\002'; {command}; printf '\\001'"));
        self.send(b"\r");
        let limit = Instant::now() + Duration::from_secs(10);
        while !self.since(before).contains(end) && Instant::now() < limit {
            self.read(Duration::from_millis(10));
        }
        self.settle();
        let all = self.since(before);
        let out = all.split_once(start).map_or("", |(_, rest)| rest);
        let out = out.split(end).next().unwrap_or_default();
        out.replace('\r', "").trim_matches('\n').to_owned()
    }

    fn since(&self, at: usize) -> String {
        String::from_utf8_lossy(&self.raw[at..]).into_owned()
    }

    /// Reads once. `false` when nothing came.
    pub fn read(&mut self, timeout: Duration) -> bool {
        match self.pty.read(timeout) {
            Some(bytes) if !bytes.is_empty() => {
                self.terminal.process(&bytes);
                self.reply(&bytes);
                self.raw.extend(bytes);
                true
            }
            _ => false,
        }
    }

    /// What a terminal answers when it is asked where the cursor is (fzf does
    /// not draw until it knows) and what it is.
    fn reply(&mut self, bytes: &[u8]) {
        let asks = |text: &[u8]| bytes.windows(text.len()).any(|w| w == text);
        if asks(b"\x1b[6n") {
            let (row, column) = self.screen().cursor_position();
            self.send(format!("\x1b[{};{}R", row + 1, column + 1).as_bytes());
        }
        if asks(b"\x1b]11;?")
            && let Some(background) = &self.background
        {
            let answer = format!("\x1b]11;{background}\x1b\\");
            self.send(answer.as_bytes());
        }
        if asks(b"\x1b[c") {
            self.send(b"\x1b[?62;c");
        }
    }

    /// Until nothing more comes for `calm`, and it is because nobody has
    /// anything to do: in a machine with a lot of work a shell can say nothing
    /// for a while only because its turn has not come.
    pub fn quiet(&mut self, calm: Duration) {
        let limit = Instant::now() + Duration::from_secs(20);
        while (self.read(calm) || self.busy()) && Instant::now() < limit {}
    }

    /// Whether the shell, something it runs or its daemon is running, or would
    /// be if it had a processor.
    fn busy(&self) -> bool {
        let mut left = vec![self.pid()];
        while let Some(pid) = left.pop() {
            if running(pid) {
                return true;
            }
            left.extend(children(pid));
        }
        // What went away from it: the daemon, the ones that make the index of
        // files, the one that reads repositories for powerlevel10k.
        anyone(&self.home, running)
    }

    /// Until the answers of the daemon are on the screen.
    pub fn settle(&mut self) {
        self.quiet(Duration::from_millis(40));
    }

    /// Until something is true of the shell; `false` when it never was.
    pub fn until(&mut self, seconds: u64, check: impl Fn(&Self) -> bool) -> bool {
        let limit = Instant::now() + Duration::from_secs(seconds);
        while !check(self) {
            if Instant::now() > limit {
                return false;
            }
            self.read(Duration::from_millis(10));
        }
        true
    }

    /// Another size for the window. What was written stays where it was: the
    /// screen here does not flow into the new width as in a real terminal.
    pub fn resize(&mut self, rows: u16, columns: u16) {
        self.terminal.screen_mut().set_size(rows, columns);
        self.pty.resize(rows, columns);
        self.settle();
    }

    /// The rows of the screen that have something, up to the cursor's, without
    /// the blanks at their end.
    pub fn rows(&self) -> Vec<String> {
        let screen = self.screen();
        let columns = screen.size().1;
        let last = usize::from(screen.cursor_position().0);
        let rows = screen.rows(0, columns).map(|r| r.trim_end().to_owned());
        rows.take(last + 1).collect()
    }

    pub fn screen(&self) -> &vt100::Screen {
        self.terminal.screen()
    }

    pub fn text(&self) -> String {
        self.screen().contents()
    }

    /// The look of the last place on the screen where `text` is. `None` when
    /// it is not there, or not all of it looks the same.
    pub fn look(&self, text: &str) -> Option<Style> {
        let styles = self.looks(text)?;
        let first = styles.first()?.clone();
        styles.iter().all(|s| *s == first).then_some(first)
    }

    /// The look of each character of `text`.
    pub fn looks(&self, text: &str) -> Option<Vec<Style>> {
        let screen = self.screen();
        let (rows, columns) = screen.size();
        // As one long line: a command can wrap.
        let mut cells = Vec::new();
        for row in 0..rows {
            for column in 0..columns {
                let cell = screen.cell(row, column)?;
                if !cell.is_wide_continuation() {
                    let shown = if cell.has_contents() {
                        cell.contents()
                    } else {
                        " "
                    };
                    cells.push((shown.to_owned(), style(cell)));
                }
            }
        }
        let wanted: Vec<String> = text.chars().map(String::from).collect();
        cells
            .windows(wanted.len())
            .rev()
            .find(|w| w.iter().map(|c| &c.0).eq(&wanted))
            .map(|w| w.iter().map(|c| c.1.clone()).collect())
    }
}

/// Whether there is a process of a home, of those that `which` says.
pub(crate) fn anyone(home: &Path, which: fn(i32) -> bool) -> bool {
    let mine = format!("HOME={}", home.display());
    let all = std::fs::read_dir("/proc").into_iter().flatten().flatten();
    all.filter_map(|p| p.file_name().to_str()?.parse().ok())
        .filter(|pid| which(*pid))
        .any(|pid| {
            let set = std::fs::read(format!("/proc/{pid}/environ")).unwrap_or_default();
            set.split(|b| *b == 0).any(|v| v == mine.as_bytes())
        })
}

pub(crate) fn children(pid: i32) -> Vec<i32> {
    let list = std::fs::read_to_string(format!("/proc/{pid}/task/{pid}/children"));
    let list = list.unwrap_or_default();
    list.split_whitespace()
        .filter_map(|c| c.parse().ok())
        .collect()
}

/// Whether any thread of a process is running or waiting for its turn.
fn running(pid: i32) -> bool {
    let threads = std::fs::read_dir(format!("/proc/{pid}/task"));
    threads.into_iter().flatten().flatten().any(|thread| {
        let stat = std::fs::read_to_string(thread.path().join("stat")).unwrap_or_default();
        // The name goes in parentheses, and can have anything in it.
        let state = stat.rsplit_once(") ").map(|(_, rest)| rest.as_bytes()[0]);
        matches!(state, Some(b'R' | b'D'))
    })
}

fn style(cell: &vt100::Cell) -> Style {
    let color = |color| match color {
        vt100::Color::Default => String::new(),
        vt100::Color::Idx(index) => index.to_string(),
        vt100::Color::Rgb(r, g, b) => format!("#{r:02x}{g:02x}{b:02x}"),
    };
    Style {
        fg: color(cell.fgcolor()),
        bg: color(cell.bgcolor()),
        bold: cell.bold(),
        underline: cell.underline(),
        inverse: cell.inverse(),
    }
}
