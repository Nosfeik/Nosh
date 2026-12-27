//! The picker: what was typed, the list under it, and what the line the ghost
//! is on has inside. It takes some rows under the cursor, never the whole
//! screen, and gives them back as they were.

pub mod keys;
pub mod line;
pub mod term;

use crate::engine::Desk;
use crate::preview;
use crate::source::{Answer, Empty, Item, Show, Source};
use crate::wordlists::Counts;
use crate::words::count;
use keys::{Decoder, Event};
use line::{Ink, Line, wide, window};
use nosh_config::section::Look;
use nosh_config::{Depth, Mode, Palette};
use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;
use term::{Terminal, Waker, wait};

pub struct Options {
    /// Called by a widget of the line editor.
    pub editing: bool,
    /// What is typed already.
    pub typed: String,
    pub many: bool,
    /// How much of the width, in hundredths, is for what the line the ghost is
    /// on has inside; 0 when there is nothing to see.
    pub preview: usize,
    pub terms: Terms,
    /// A terminal without the pictures of the fonts.
    pub plain: bool,
    pub counts: Arc<Counts>,
}

/// The colors in force, and what they come from.
#[derive(Debug, Clone, Default)]
pub struct Terms {
    pub look: Look,
    /// The theme of the terminal, when it is known.
    pub mode: Option<Mode>,
    /// The theme until the terminal says its own.
    pub system: Option<Mode>,
    pub depth: Depth,
    /// What was asked for with variables, as the daemon takes them.
    pub variables: BTreeMap<String, String>,
}

impl Terms {
    pub fn palette(&self) -> Palette {
        let mode = self.look.theme.or(self.mode).or(self.system);
        Palette::new(
            mode.unwrap_or(Mode::Dark),
            self.look.accent,
            self.look.mine,
            self.look.error,
        )
    }

    /// What the daemon has to know to paint for this terminal, in pairs.
    pub fn context(&self) -> Vec<Vec<u8>> {
        let var = |name: &str| std::env::var(name).unwrap_or_default();
        let variables: Vec<String> = self
            .variables
            .iter()
            .map(|(name, value)| format!("{name}\0{value}"))
            .collect();
        [
            ("cwd", var("PWD")),
            ("home", var("HOME")),
            ("path", var("PATH")),
            ("background", var("NOSH_BACKGROUND")),
            ("variables", variables.join("\0")),
            // The regions in bytes.
            ("multibyte", "0".to_owned()),
        ]
        .into_iter()
        .flat_map(|(name, value)| [name.as_bytes().to_vec(), value.into_bytes()])
        .collect()
    }
}

pub enum End {
    Chosen {
        items: Vec<Item>,
        /// Alt+Enter: to go to where it is.
        folder: bool,
        /// Keys typed after that.
        rest: Vec<u8>,
    },
    Left,
}

/// How long a key waits for its answer to be drawn with it.
const TOGETHER: i32 = 4;
/// What comes after an Escape comes sooner than this, or it was the key.
const ESCAPE: i32 = 30;
/// Before the text: the ghost, or the dot of the ones chosen.
const EDGE: usize = 3;

pub fn run(source: Arc<dyn Source>, desk: &Arc<Desk>, options: Options) -> io::Result<End> {
    let mut terminal = Terminal::open(options.editing)?;
    let waker = Waker::new()?;
    {
        let (source, desk, waker) = (source.clone(), desk.clone(), waker.clone());
        let _ = std::thread::Builder::new().spawn(move || desk.serve(&*source, || waker.wake()));
    }
    let side = Arc::new(Side::default());
    {
        let (side, waker, counts) = (side.clone(), waker.clone(), options.counts.clone());
        let terms = options.terms.clone();
        let _ =
            std::thread::Builder::new().spawn(move || side.serve(&counts, terms, || waker.wake()));
    }
    let crowd = Arc::new(Crowd::default());
    {
        let (crowd, source, waker) = (crowd.clone(), source.clone(), waker.clone());
        let _ = std::thread::Builder::new().spawn(move || crowd.serve(&*source, || waker.wake()));
    }
    let mut picker = Picker {
        turn: desk.ask(&options.typed),
        palette: options.terms.palette(),
        caret: options.typed.chars().count(),
        typed: options.typed.chars().collect(),
        preview: options.preview,
        desk: desk.clone(),
        source,
        side,
        crowd,
        options,
        answer: Arc::new(Empty),
        fresh: false,
        heard: 0,
        rank: 0,
        top: 0,
        chosen: Vec::new(),
        pressed: None,
        page: (Show::Nothing, Vec::new()),
        shape: Shape::default(),
        drawn: Vec::new(),
        row: 0,
        anchor: None,
        resized: false,
        asked: 0,
    };
    let end = picker.go(&mut terminal, &waker);
    desk.close();
    let late = picker.leave(&mut terminal);
    end.map(|end| match end {
        End::Chosen {
            items,
            folder,
            mut rest,
        } => {
            rest.extend(late);
            let rest = keys::typed(&rest);
            End::Chosen {
                items,
                folder,
                rest,
            }
        }
        End::Left => End::Left,
    })
}

/// Where everything goes, in rows and columns.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Shape {
    /// All the rows, the one where one types included.
    rows: usize,
    columns: usize,
    /// Rows of the list, and its columns.
    list: usize,
    wide: usize,
    /// Row and column of the preview, and its size.
    page: Option<(usize, usize, usize, usize)>,
}

impl Shape {
    fn new(rows: u16, columns: u16, preview: usize) -> Self {
        let (tall, columns) = (usize::from(rows), usize::from(columns));
        let rows = (tall * 45 / 100)
            .clamp(9, 20)
            .min(tall.saturating_sub(1))
            .max(1);
        // The last column is left alone: some terminals jump to the next row.
        let columns = columns.saturating_sub(1).max(1);
        let mut shape = Self {
            rows,
            columns,
            list: rows - 1,
            wide: columns,
            page: None,
        };
        if preview == 0 {
            return shape;
        }
        if columns >= 90 {
            let page = (columns * preview / 100).min(90);
            shape.wide = columns - page - 3;
            shape.page = Some((1, columns - page, page, rows - 1));
        } else if tall >= 20 {
            let page = 6;
            shape.rows = (rows + 4).min(tall - 1);
            shape.list = shape.rows - page - 2;
            shape.page = Some((
                shape.list + 2,
                EDGE,
                columns.saturating_sub(EDGE).max(1),
                page,
            ));
        }
        shape
    }
}

struct Picker {
    options: Options,
    source: Arc<dyn Source>,
    desk: Arc<Desk>,
    side: Arc<Side>,
    crowd: Arc<Crowd>,
    palette: Palette,
    typed: Vec<char>,
    /// Where one types, in characters.
    caret: usize,
    turn: u64,
    answer: Arc<dyn Answer>,
    /// Whether the answer is to what is typed now, and how much news it knew.
    fresh: bool,
    heard: u64,
    /// The line the ghost is on, and the first one that is seen.
    rank: usize,
    top: usize,
    chosen: Vec<Item>,
    /// The one the button went down on, if the ghost was there already.
    pressed: Option<usize>,
    /// As in [`Options`]; 0 while it is hidden.
    preview: usize,
    /// The preview, and what it is of.
    page: (Show, Vec<Line>),
    shape: Shape,
    /// The rows as they are on the screen.
    drawn: Vec<String>,
    /// The row where the cursor was left: 0 is the one of the shell.
    row: usize,
    /// The row of the shell in the screen, from 1, once the terminal says it.
    anchor: Option<u16>,
    resized: bool,
    /// Questions the terminal has not answered.
    asked: usize,
}

/// What a key led to.
enum Step {
    Same,
    Draw,
    /// Something else is typed.
    Search,
    End(End),
}

impl Picker {
    fn go(&mut self, terminal: &mut Terminal, waker: &Waker) -> io::Result<End> {
        self.make_room(terminal)?;
        let mut decoder = Decoder {
            bytes: std::mem::take(&mut terminal.early),
        };
        let mut early = decoder.waiting();
        self.draw(terminal)?;
        loop {
            let waiting = decoder.waiting();
            let [keys, signal, woken] = wait(
                [terminal.fd(), terminal.signals(), waker.fd()],
                match (early, waiting) {
                    (true, _) => 0,
                    (_, true) => ESCAPE,
                    _ => -1,
                },
            );
            let mut draw = false;
            let mut search = false;
            if signal {
                for signal in terminal.take_signals() {
                    if signal != libc::SIGWINCH {
                        return Ok(End::Left);
                    }
                }
                self.resize(terminal)?;
                draw = true;
            }
            if keys && terminal.read(&mut decoder.bytes)? == 0 {
                return Ok(End::Left);
            }
            let late = waiting && !keys && !std::mem::take(&mut early);
            while let Some(event) = decoder.next(late) {
                match self.event(event) {
                    Step::Same => {}
                    Step::Draw => draw = true,
                    Step::Search => search = true,
                    Step::End(End::Chosen { items, folder, .. }) => {
                        let rest = std::mem::take(&mut decoder.bytes);
                        return Ok(End::Chosen {
                            items,
                            folder,
                            rest,
                        });
                    }
                    Step::End(End::Left) => return Ok(End::Left),
                }
            }
            if search {
                // Nearly always the answer is there before the eye.
                wait([waker.fd()], TOGETHER);
                draw = true;
            }
            if woken || search {
                waker.quiet();
                draw |= self.news();
            }
            if draw {
                self.draw(terminal)?;
            }
        }
    }

    /// Takes what the other threads have left.
    fn news(&mut self) -> bool {
        let mut some = false;
        if let Some(done) = self.desk.take().filter(|d| d.turn == self.turn) {
            self.answer = done.answer;
            self.heard = done.news;
            self.fresh = true;
            some = true;
        }
        if let Some(page) = self.side.take() {
            self.page = page;
            some = true;
        }
        if self.crowd.take() {
            // Maybe about the one that is seen, too.
            self.side.again();
            some = true;
        }
        some
    }

    fn total(&self) -> usize {
        self.answer.total()
    }

    fn event(&mut self, event: Event) -> Step {
        let page = self.shape.list.max(1);
        let last = self.total().saturating_sub(1);
        match event {
            Event::Enter => return self.choose(false),
            Event::AltEnter => return self.choose(true),
            Event::Escape | Event::Ctrl('c' | 'g') => return Step::End(End::Left),
            Event::Ctrl('d') if self.typed.is_empty() => return Step::End(End::Left),
            Event::Up | Event::Ctrl('p' | 'k') | Event::WheelUp => {
                self.rank = self.rank.saturating_sub(1)
            }
            Event::Down | Event::Ctrl('n' | 'j') | Event::WheelDown => {
                self.rank = (self.rank + 1).min(last)
            }
            Event::PageUp => self.rank = self.rank.saturating_sub(page),
            Event::PageDown => self.rank = (self.rank + page).min(last),
            Event::Tab => {
                self.toggle();
                self.rank = (self.rank + 1).min(last);
            }
            Event::BackTab => {
                self.toggle();
                self.rank = self.rank.saturating_sub(1);
            }
            // On the one the ghost is on, a click is Enter; it ends when the
            // button does, or that would be left for the shell to read.
            Event::Press(row, _) => {
                let Some(rank) = self.line_at(row) else {
                    return Step::Same;
                };
                self.pressed = (rank == self.rank).then_some(rank);
                self.rank = rank;
            }
            Event::Release(row, _) => {
                let pressed = self.pressed.take();
                if pressed.is_some() && pressed == self.line_at(row) {
                    return self.choose(false);
                }
                return Step::Same;
            }
            Event::Char(c) => return self.insert(&[c]),
            Event::Paste(text) => {
                let text: Vec<char> = text
                    .chars()
                    .map(|c| if c.is_control() { ' ' } else { c })
                    .collect();
                return self.insert(&text);
            }
            Event::Backspace if self.typed.is_empty() => {
                if self.source.filter().is_none() {
                    return Step::Same;
                }
                self.source.unfilter();
                return self.search();
            }
            Event::Backspace => return self.erase(self.caret.saturating_sub(1), self.caret),
            Event::Delete | Event::Ctrl('d') => return self.erase(self.caret, self.caret + 1),
            Event::Ctrl('w') => return self.erase(self.word_left(), self.caret),
            Event::Alt('d') => return self.erase(self.caret, self.word_right()),
            Event::Ctrl('u') => return self.erase(0, self.caret),
            Event::Left | Event::Ctrl('b') => self.caret = self.caret.saturating_sub(1),
            Event::Right | Event::Ctrl('f') => self.caret = (self.caret + 1).min(self.typed.len()),
            Event::WordLeft | Event::Alt('b') => self.caret = self.word_left(),
            Event::WordRight | Event::Alt('f') => self.caret = self.word_right(),
            Event::Home | Event::Ctrl('a') => self.caret = 0,
            Event::End | Event::Ctrl('e') => self.caret = self.typed.len(),
            Event::Alt('<') => self.rank = 0,
            Event::Alt('>') => self.rank = last,
            // Ctrl+/ is this for a terminal.
            Event::Ctrl('_') if self.options.preview > 0 => {
                self.preview = if self.preview > 0 {
                    0
                } else {
                    self.options.preview
                };
                self.drawn.clear();
            }
            Event::Ctrl('r') => {
                if self.source.turn() {
                    return self.search();
                }
                return Step::Same;
            }
            Event::Theme(mode) => {
                self.asked = self.asked.saturating_sub(1);
                if self.options.terms.look.theme.is_some() || self.palette.mode == mode {
                    return Step::Same;
                }
                self.options.terms.mode = Some(mode);
                self.palette = self.options.terms.palette();
                self.drawn.clear();
            }
            Event::At(row, _) => {
                self.asked = self.asked.saturating_sub(1);
                // It was asked from the row where one types.
                self.anchor = row.checked_sub(1);
                return Step::Same;
            }
            Event::Ctrl(_) | Event::Alt(_) | Event::Nothing => return Step::Same,
        }
        Step::Draw
    }

    fn insert(&mut self, text: &[char]) -> Step {
        self.typed
            .splice(self.caret..self.caret, text.iter().copied());
        self.caret += text.len();
        self.search()
    }

    fn erase(&mut self, from: usize, to: usize) -> Step {
        let to = to.min(self.typed.len());
        if from >= to {
            return Step::Same;
        }
        self.typed.drain(from..to);
        self.caret = from;
        self.search()
    }

    /// Asks for what is typed now. At once, since an Enter can come right
    /// after it.
    fn search(&mut self) -> Step {
        let typed: String = self.typed.iter().collect();
        self.turn = self.desk.ask(&typed);
        self.fresh = false;
        (self.rank, self.top) = (0, 0);
        Step::Search
    }

    fn word_left(&self) -> usize {
        let before = &self.typed[..self.caret];
        let word = before
            .iter()
            .rposition(|c| c.is_alphanumeric())
            .unwrap_or(0);
        before[..word]
            .iter()
            .rposition(|c| !c.is_alphanumeric())
            .map_or(0, |at| at + 1)
    }

    fn word_right(&self) -> usize {
        let after = &self.typed[self.caret..];
        let word = after
            .iter()
            .position(|c| c.is_alphanumeric())
            .unwrap_or(after.len());
        let end = after[word..].iter().position(|c| !c.is_alphanumeric());
        end.map_or(self.typed.len(), |at| self.caret + word + at)
    }

    fn toggle(&mut self) {
        let Some(item) = self.answer.item(self.rank).filter(|_| self.options.many) else {
            return;
        };
        match self.chosen.iter().position(|c| c.value == item.value) {
            Some(at) => {
                self.chosen.remove(at);
            }
            None => self.chosen.push(item),
        }
    }

    /// The place in the list of what is in a row of the screen.
    fn line_at(&self, row: u16) -> Option<usize> {
        let line = usize::from(row).checked_sub(usize::from(self.anchor?) + 2)?;
        let rank = self.top + line;
        (line < self.shape.list && rank < self.total()).then_some(rank)
    }

    fn choose(&mut self, folder: bool) -> Step {
        let mut items = std::mem::take(&mut self.chosen);
        if items.is_empty() {
            // Enter can come before the answer to what was just typed, or
            // before there is any list: what is on the screen is not what was
            // meant.
            for _ in 0..500 {
                let all = || !self.source.busy() && !self.desk.newer(self.heard);
                if self.fresh && (self.total() > 0 || all()) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(1));
                self.news();
            }
            items.extend(self.answer.item(self.rank));
        }
        if items.is_empty() {
            return Step::Same;
        }
        Step::End(End::Chosen {
            items,
            folder,
            rest: Vec::new(),
        })
    }

    // ------------------------------------------------------------ drawing

    /// Makes sure that there are enough rows under the cursor. A line feed
    /// moves what is above when there are not, and keeps the column.
    fn make_room(&mut self, terminal: &mut Terminal) -> io::Result<()> {
        self.shape = Shape::new(terminal.rows, terminal.columns, self.preview);
        let rows = self.shape.rows;
        let mut out = "\n".repeat(rows);
        out.push_str(&format!("\x1b[{rows}A"));
        if !self.resized {
            out.push_str("\x1b7");
        }
        self.row = 0;
        self.drawn.clear();
        terminal.write(out.as_bytes())
    }

    fn resize(&mut self, terminal: &mut Terminal) -> io::Result<()> {
        terminal.measure();
        self.resized = true;
        self.anchor = None;
        // The cursor is in the row where one types, the first of ours, and
        // stayed with it when the terminal laid out its rows again.
        terminal.write(b"\r\x1b[J\x1b[A")?;
        self.make_room(terminal)
    }

    /// Everything as it was before. Gives what was typed in the meantime.
    fn leave(&mut self, terminal: &mut Terminal) -> Vec<u8> {
        let mut out = String::new();
        self.go_to(1, &mut out);
        out.push_str("\r\x1b[J");
        out.push_str(if self.resized { "\x1b[A" } else { "\x1b8" });
        let _ = terminal.write(out.as_bytes());
        // An answer that comes later would be typed in the line.
        let mut decoder = Decoder::default();
        let mut late = Vec::new();
        while self.asked > 0 && wait([terminal.fd()], 40) == [true] {
            let from = late.len();
            if !matches!(terminal.read(&mut late), Ok(1..)) {
                break;
            }
            decoder.bytes.extend_from_slice(&late[from..]);
            while let Some(event) = decoder.next(false) {
                if matches!(event, Event::At(..) | Event::Theme(_)) {
                    self.asked = self.asked.saturating_sub(1);
                }
            }
        }
        late
    }

    fn go_to(&mut self, row: usize, out: &mut String) {
        if row < self.row {
            out.push_str(&format!("\x1b[{}A", self.row - row));
        } else if row > self.row {
            out.push_str(&format!("\x1b[{}B", row - self.row));
        }
        self.row = row;
    }

    fn draw(&mut self, terminal: &mut Terminal) -> io::Result<()> {
        let first = self.drawn.is_empty();
        if self.shape != Shape::new(terminal.rows, terminal.columns, self.preview) {
            // The preview came or went, and maybe the rows are not enough.
            let mut out = String::new();
            self.go_to(0, &mut out);
            let shape = Shape::new(terminal.rows, terminal.columns, self.preview);
            if shape.rows > self.shape.rows {
                out.push_str(&"\n".repeat(shape.rows));
                out.push_str(&format!("\x1b[{}A", shape.rows));
                if !self.resized {
                    // The same place, now that the screen may have moved.
                    out.push_str("\x1b7");
                }
                self.anchor = None;
            }
            out.push_str("\n\r\x1b[J\x1b[A");
            self.shape = shape;
            terminal.write(out.as_bytes())?;
        }
        let (lines, caret) = self.compose();
        let mut out = String::from("\x1b[?2026h\x1b[?25l");
        let mut painted = String::new();
        self.drawn.resize(self.shape.rows, String::new());
        for (at, line) in lines.iter().enumerate() {
            painted.clear();
            line.paint(&self.palette, self.options.terms.depth, &mut painted);
            if self.drawn[at] != painted {
                self.go_to(at + 1, &mut out);
                out.push('\r');
                out.push_str(&painted);
                out.push_str("\x1b[K");
                self.drawn[at].clone_from(&painted);
            }
        }
        self.go_to(1, &mut out);
        out.push('\r');
        if caret > 0 {
            out.push_str(&format!("\x1b[{caret}C"));
        }
        out.push_str("\x1b[?25h\x1b[?2026l");
        if first {
            // Where it all is, for the mouse; nobody waits for the answer.
            out.push_str("\x1b[6n");
            self.asked += 1;
            if self.options.terms.mode.is_none() && self.options.terms.look.theme.is_none() {
                out.push_str("\x1b]11;?\x1b\\");
                self.options.terms.mode = Some(self.palette.mode);
                self.asked += 1;
            }
        }
        terminal.write(out.as_bytes())
    }

    /// The rows, and the column of the cursor in the first one.
    fn compose(&mut self) -> (Vec<Line>, usize) {
        let shape = self.shape;
        let total = self.total();
        self.rank = self.rank.min(total.saturating_sub(1));
        // The ghost is never at the very edge while there is more that way.
        let edge = usize::from(shape.list > 4);
        let list = shape.list.max(1);
        self.top = self.top.min(self.rank.saturating_sub(edge));
        if self.rank + 1 + edge > self.top + list {
            self.top = self.rank + 1 + edge - list;
        }
        self.top = self.top.min(total.saturating_sub(list));

        let items: Vec<Item> = (self.top..total.min(self.top + list))
            .map_while(|rank| self.answer.item(rank))
            .collect();
        let here = items.get(self.rank - self.top);
        if shape.page.is_some() {
            let show = here.map(|i| i.show.clone()).unwrap_or_default();
            let (_, _, wide, rows) = shape.page.unwrap_or_default();
            self.side.ask(show, wide, rows);
        }
        let (head, caret) = self.head();
        let mut lines = vec![head];
        lines.extend(self.rows(&items));
        lines.resize(shape.rows, Line::default());
        let page = shape.page.filter(|_| !self.page.1.is_empty());
        if let Some((row, column, wide, rows)) = page {
            for at in 0..rows {
                let Some(line) = lines.get_mut(row + at) else {
                    break;
                };
                let text = self.page.1.get(at).cloned().unwrap_or_default();
                if row == 1 {
                    line.fill(column - 2);
                    line.push(Ink::Rule, "│");
                }
                if text.width > 0 && text.width <= wide {
                    line.fill(column);
                    line.append(text);
                }
            }
        }
        self.crowd.ask(items);
        (lines, caret)
    }

    fn sign(&self, picture: &'static str, plain: &'static str) -> &'static str {
        if self.options.plain { plain } else { picture }
    }

    /// The row where one types: what it is limited to, what is typed, and how
    /// many there are.
    fn head(&self) -> (Line, usize) {
        let mut line = Line::default();
        line.push(Ink::Prompt, self.sign("❯", ">"));
        line.fill(EDGE);
        if let Some(filter) = self.source.filter() {
            line.push(Ink::Chip, &format!(" {filter} "));
            line.push(Ink::Faint, "  ");
        }
        let mut right = Line::default();
        if !self.chosen.is_empty() {
            right.push(
                Ink::Ghost,
                &format!("{}{}  ", self.sign("•", "*"), self.chosen.len()),
            );
        }
        if self.answer.of() > 0 {
            right.push(Ink::Dim, &count(self.total() as u64));
            right.push(Ink::Faint, &format!("/{}", count(self.answer.of() as u64)));
        }
        if self.source.busy() {
            right.push(Ink::Faint, "…");
        }
        let start = line.width;
        let room = self
            .shape
            .columns
            .saturating_sub(start + right.width + 3)
            .max(8);
        // The part around the cursor, when it does not fit.
        let mut from = 0;
        let used = |from: usize| -> usize {
            self.typed[from..self.caret]
                .iter()
                .map(|c| line::width(*c))
                .sum()
        };
        while used(from) > room {
            from += 1;
        }
        let caret = start + used(from);
        for c in &self.typed[from..] {
            if line.width + line::width(*c) > start + room {
                break;
            }
            line.letter(Ink::Typed, *c);
        }
        if line.width + right.width + 2 <= self.shape.columns {
            line.fill(self.shape.columns - right.width);
            line.append(right);
        }
        (line, caret.min(self.shape.columns))
    }

    fn rows(&self, items: &[Item]) -> Vec<Line> {
        if items.is_empty() {
            let mut line = Line::default();
            // It has nothing to eat.
            if self.fresh && !self.source.busy() {
                line.push(Ink::Error, self.sign("\u{f165d}", "-"));
            }
            return vec![line];
        }
        // The notes go in columns as wide as what is seen needs.
        let columns = items.iter().map(|i| i.notes.len()).max().unwrap_or(0);
        let note = |item: &Item, at: usize| item.notes.get(at).cloned().unwrap_or_default();
        let widths: Vec<usize> = (0..columns)
            .map(|at| items.iter().map(|i| wide(&note(i, at))).max().unwrap_or(0))
            .collect();
        // Numbers to the right, words to the left.
        let numbers: Vec<bool> = (0..columns)
            .map(|at| {
                let mut some = items.iter().map(|i| note(i, at)).filter(|n| !n.is_empty());
                some.any(|n| n.starts_with(|c: char| c.is_ascii_digit()))
            })
            .collect();
        let mut notes: usize = widths.iter().filter(|w| **w > 0).map(|w| w + 2).sum();
        // In a narrow place, what it is called matters more.
        if notes + EDGE + 20 > self.shape.wide {
            notes = 0;
        }
        let room = self.shape.wide.saturating_sub(EDGE + notes);
        let grouped = self.typed.is_empty();
        let mut lines = Vec::new();
        for (at, item) in items.iter().enumerate() {
            let here = self.top + at == self.rank;
            let mut line = Line::default();
            if here {
                line.push(Ink::Ghost, self.sign("\u{f165d}", ">"));
            } else if self.chosen.iter().any(|c| c.value == item.value) {
                line.push(Ink::Ghost, self.sign("•", "*"));
            }
            let chosen = here && self.chosen.iter().any(|c| c.value == item.value);
            if chosen {
                line.push(Ink::Ghost, self.sign("•", "*"));
            }
            line.fill(EDGE);
            let marks = self.answer.marks(item);
            for (place, c) in window(&item.text, &marks, item.name, room) {
                let ink = match place {
                    None => Ink::Faint,
                    Some(place) if marks.contains(&place) => Ink::Match,
                    Some(place) if place < item.name => Ink::Dim,
                    _ if item.theirs => Ink::Target,
                    _ if here => Ink::Here,
                    _ => Ink::Text,
                };
                line.letter(ink, c);
            }
            if notes > 0 {
                line.fill(EDGE + room);
                for (column, width) in widths.iter().enumerate().filter(|(_, w)| **w > 0) {
                    line.push(Ink::Faint, "  ");
                    let text = note(item, column);
                    let before = at.checked_sub(1).map(|b| note(&items[b], column));
                    let again = grouped && !numbers[column] && before.as_ref() == Some(&text);
                    let end = line.width + width;
                    if numbers[column] {
                        line.fill(end - wide(&text));
                    }
                    if !again {
                        line.push(if here { Ink::Text } else { Ink::Dim }, &text);
                    }
                    line.fill(end);
                }
            }
            lines.push(line);
        }
        lines
    }
}

/// The thread of the preview: it only makes the last one that was asked for.
#[derive(Default)]
struct Side {
    state: Mutex<SideState>,
    changed: Condvar,
}

#[derive(Default)]
struct SideState {
    wanted: Option<(Show, usize, usize)>,
    asked: Option<(Show, usize, usize)>,
    done: Option<(Show, Vec<Line>)>,
}

impl Side {
    fn ask(&self, show: Show, wide: usize, rows: usize) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let asked = Some((show, wide, rows));
        if state.asked != asked {
            state.asked.clone_from(&asked);
            state.wanted = asked;
            self.changed.notify_all();
        }
    }

    /// What was made may not be right any more.
    fn again(&self) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.asked = None;
    }

    fn take(&self) -> Option<(Show, Vec<Line>)> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .done
            .take()
    }

    fn serve(&self, counts: &Counts, terms: Terms, tell: impl Fn()) {
        let mut painter = preview::Painter::new(terms);
        loop {
            let (show, wide, rows) = {
                let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
                loop {
                    match state.wanted.take() {
                        Some(wanted) => break wanted,
                        None => {
                            state = self
                                .changed
                                .wait(state)
                                .unwrap_or_else(PoisonError::into_inner)
                        }
                    }
                }
            };
            let lines = preview::make(&show, wide, rows, counts, &mut painter);
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            if state.asked.as_ref().is_some_and(|a| a.0 == show) {
                state.done = Some((show, lines));
                drop(state);
                tell();
            }
        }
    }
}

/// The thread that finds out more about the ones on the screen.
#[derive(Default)]
struct Crowd {
    state: Mutex<(Option<Vec<Item>>, bool)>,
    changed: Condvar,
}

impl Crowd {
    fn ask(&self, items: Vec<Item>) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.0 = Some(items);
        self.changed.notify_all();
    }

    fn take(&self) -> bool {
        std::mem::take(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner).1)
    }

    fn serve(&self, source: &dyn Source, tell: impl Fn()) {
        loop {
            let items = {
                let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
                loop {
                    match state.0.take() {
                        Some(items) => break items,
                        None => {
                            state = self
                                .changed
                                .wait(state)
                                .unwrap_or_else(PoisonError::into_inner)
                        }
                    }
                }
            };
            if source.seen(&items) {
                self.state.lock().unwrap_or_else(PoisonError::into_inner).1 = true;
                tell();
            }
        }
    }
}
