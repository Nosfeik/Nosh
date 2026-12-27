//! From the facts to the text: one file per layout, and here the pieces they
//! share. Nothing here asks the disk or the clock.

mod above;
mod below;
mod classic;
mod side;

use crate::facts::{Canvas, Facts, Git, Head, Part, Place, Tunnel, lasted, signal};
use crate::text::{Ink, Text, middle};
use nosh_config::section::Commands;
use nosh_config::section::{Layout, Mark, Past, Piece};
use nosh_config::{Config, Theme, Token};

/// Below these many columns the layouts say less.
const NARROW: usize = 60;
/// Below these, only the mark and the command.
const TINY: usize = 24;
/// Between two pieces.
const GAP: usize = 2;

/// A prompt, ready until Enter: what goes at the right yields as one types,
/// and nobody has to be asked again.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Drawn {
    /// Full lines over the one of the command.
    pub above: Option<Text>,
    /// What is before the command.
    pub left: Text,
    /// At its right, from all of it to nearly nothing. The last step, nothing,
    /// is not written.
    pub right: Vec<Text>,
    /// The line under the command.
    pub below: Option<Text>,
    /// What the prompt shrinks to with Enter.
    pub past: Text,
}

impl Drawn {
    /// The column where the command starts.
    pub fn at(&self) -> usize {
        self.left.width()
    }

    /// The fullest right side that leaves two cells after `used` cells of
    /// command.
    pub fn right_for(&self, used: usize, canvas: &Canvas) -> Option<&Text> {
        let room = canvas
            .columns
            .checked_sub(self.at() + used + GAP + canvas.indent)?;
        self.right.iter().find(|r| r.width() <= room)
    }
}

pub fn draw(facts: &Facts, config: &Config, theme: &Theme, canvas: &Canvas) -> Drawn {
    let pen = Pen {
        facts,
        config: &config.prompt,
        canvas: *canvas,
        marked: theme.palette.marked || config.line.commands == Commands::Marked,
        band: None,
    };
    let mut drawn = if canvas.columns < TINY {
        Drawn {
            left: pen.start(),
            ..Drawn::default()
        }
    } else {
        match config.prompt.layout {
            Layout::Classic => classic::draw(&pen),
            Layout::Side => side::draw(&pen),
            Layout::Above => above::draw(&pen),
            Layout::Below => below::draw(&pen),
        }
    };
    drawn.past = pen.past();
    drawn
}

/// The prompt zsh draws by itself when nobody answers, in pieces.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Rest {
    /// The mark after a command that went well, and after one that did not.
    pub mark: [Text; 2],
    /// With `~` for the folder.
    pub dir: Text,
    pub arrow: [Text; 2],
    /// With `@` for the code.
    pub result: Text,
}

pub fn rest(facts: &Facts, config: &Config, theme: &Theme, canvas: &Canvas) -> Rest {
    let end = |failed| {
        let facts = Facts {
            failed,
            root: facts.root,
            container: facts.container.clone(),
            ..Facts::default()
        };
        let pen = Pen {
            facts: &facts,
            config: &config.prompt,
            canvas: *canvas,
            marked: theme.palette.marked,
            band: None,
        };
        let mark = match config.prompt.layout {
            Layout::Classic => classic::mark(&pen),
            _ => pen.start(),
        };
        (mark, pen.arrow())
    };
    let (good, bad) = (end(None), end(Some(1)));
    let pictures = canvas.pictures;
    Rest {
        mark: [good.0, bad.0],
        dir: Text::of(if pictures { "\u{f07c} ~" } else { "~" }, MINE),
        arrow: [good.1, bad.1],
        result: Text::of(if pictures { "× @" } else { "x @" }, WRONG),
    }
}

const MINE: Ink = Ink::new(Token::Mine);
const THEIRS: Ink = Ink::new(Token::Accent).bold();
const WRONG: Ink = Ink::new(Token::Error).bold();
const QUIET: Ink = Ink::new(Token::Dim);

#[derive(Clone, Copy)]
struct Pen<'a> {
    facts: &'a Facts,
    config: &'a nosh_config::section::Prompt,
    canvas: Canvas,
    /// The accent alone does not tell theirs from mine.
    marked: bool,
    /// The background everything is over.
    band: Option<Token>,
}

impl Pen<'_> {
    fn text(&self, text: &str, ink: Ink) -> Text {
        Text::of(text, ink.on(self.band))
    }

    fn gap(&self, cells: usize) -> Text {
        match self.band {
            Some(_) => self.text(&" ".repeat(cells), MINE),
            None => Text::blank(cells),
        }
    }

    fn has(&self, piece: Piece) -> bool {
        self.config.pieces.contains(&piece)
    }

    fn narrow(&self) -> bool {
        self.canvas.columns < NARROW
    }

    /// Joins the pieces that say something.
    fn join(&self, pieces: impl IntoIterator<Item = Text>, cells: usize) -> Text {
        let mut line = Text::default();
        for piece in pieces.into_iter().filter(|p| !p.is_empty()) {
            if !line.is_empty() {
                line.add(self.gap(cells));
            }
            line.add(piece);
        }
        line
    }

    // -------------------------------------------------------- the mark

    fn wrong(&self) -> bool {
        self.facts.failed.is_some() || self.fallen()
    }

    fn fallen(&self) -> bool {
        matches!(self.facts.tunnel, Tunnel::Down(_)) && self.facts.target.is_some()
    }

    /// Two cells: the drawings of the font are wider than one.
    fn mark(&self) -> Text {
        let mark = if self.canvas.pictures {
            self.config.mark
        } else {
            Mark::None
        };
        let accent = Ink::new(Token::Accent);
        let wrong = Ink::new(Token::Error);
        match mark {
            Mark::Ghost => {
                let shape = if self.fallen() {
                    "\u{f165c} "
                } else if self.facts.root {
                    "\u{f02a0} "
                } else {
                    "\u{f165d} "
                };
                self.text(shape, if self.wrong() { wrong } else { accent })
            }
            Mark::Logo => self.text(&format!("{} ", self.canvas.logo), accent),
            Mark::None => {
                let sign = match (self.facts.root, self.canvas.pictures) {
                    (true, _) => "# ",
                    (false, true) => "› ",
                    (false, false) => "> ",
                };
                self.text(sign, if self.wrong() { wrong } else { accent }.bold())
            }
        }
    }

    fn is_ghost(&self) -> bool {
        self.config.mark == Mark::Ghost && self.canvas.pictures
    }

    /// The mark, and what goes stuck to it.
    fn start(&self) -> Text {
        let mut line = self.mark();
        if self.is_ghost() {
            line.add(self.jobs());
        }
        line.add(self.gap(1));
        line
    }

    /// A dot for each job behind.
    fn jobs(&self) -> Text {
        let dot = if self.canvas.pictures { "•" } else { "." };
        let text = match self.facts.jobs {
            n @ 0..=3 => dot.repeat(n),
            n => format!("{dot}{n}"),
        };
        self.text(&text, Ink::new(Token::Accent))
    }

    /// Without the ghost, the dots go at the right.
    fn loose_jobs(&self) -> Text {
        if self.is_ghost() {
            Text::default()
        } else {
            self.jobs()
        }
    }

    // -------------------------------------------------------- the pieces

    /// Something of theirs, marked with a background when the color is not
    /// enough.
    fn theirs(&self, text: &str) -> Text {
        if self.marked && self.band.is_none() {
            let ink = Ink::new(Token::Text).bold().on(Some(Token::AccentDim));
            Text::of(&format!(" {text} "), ink)
        } else {
            self.text(text, THEIRS)
        }
    }

    /// `user@host`: always said, whatever the pieces are.
    fn remote(&self) -> Text {
        let remote = self.facts.remote.as_deref();
        remote.map_or_else(Text::default, |r| self.theirs(r))
    }

    /// The machine, out of the classic layout.
    fn machine(&self) -> Text {
        if self.facts.remote.is_some() {
            return self.remote();
        }
        if !self.has(Piece::Machine) {
            return Text::default();
        }
        match &self.facts.container {
            Some(name) => self.text(name, QUIET),
            None if self.facts.root => self.text("root", Ink::new(Token::Text).bold()),
            None => Text::default(),
        }
    }

    fn result(&self) -> Text {
        let cross = if self.canvas.pictures { "×" } else { "x" };
        let failed = self.facts.failed.map(|code| {
            let code = signal(code).map_or_else(|| code.to_string(), str::to_owned);
            self.text(&format!("{cross} {code}"), WRONG)
        });
        let took = self.facts.took.map(|s| self.text(&lasted(s), QUIET));
        self.join(failed.into_iter().chain(took), GAP)
    }

    fn tunnel(&self) -> Text {
        match &self.facts.tunnel {
            Tunnel::Up(address) => self.text(address, MINE),
            Tunnel::Down(name) if self.facts.target.is_some() => {
                let cross = if self.canvas.pictures { "×" } else { "x" };
                self.text(&format!("{cross} {name}"), WRONG)
            }
            _ => Text::default(),
        }
    }

    fn target(&self) -> Text {
        let target = self.facts.target.as_deref();
        let outside = self.facts.outside.as_deref();
        self.join(
            [
                outside.map_or_else(Text::default, |name| self.text(name, QUIET)),
                target.map_or_else(Text::default, |t| self.theirs(t)),
            ],
            GAP,
        )
    }

    fn git(&self, most: usize) -> Text {
        let Some(Git {
            head,
            changes,
            stale,
        }) = &self.facts.git
        else {
            return Text::default();
        };
        let ink = |color| Ink::new(if *stale { Token::Short } else { color });
        let icon = self.config.layout == Layout::Classic && self.canvas.pictures;
        let mut line = self.text(if icon { "\u{f126} " } else { "" }, ink(Token::Mine));
        let name = match head {
            // Twelve and twelve.
            Head::Branch(name) if most == BRANCH && name.chars().count() > most => middle(name, 25),
            Head::Branch(name) if name.chars().count() > most => {
                middle(name, (most - 1) / 2 * 2 + 1)
            }
            Head::Branch(name) => name.clone(),
            Head::Commit(id) => format!("@{id}"),
        };
        line.add(self.text(&name, ink(Token::Mine)));
        for (sign, count) in [("↓", changes.behind), ("↑", changes.ahead)] {
            if count > 0 {
                line.add(self.text(&format!(" {sign}{count}"), ink(Token::Mine)));
            }
        }
        if let Some(action) = changes.action {
            line.add(self.text(&format!(" {action}"), ink(Token::Change)));
        }
        for (sign, count) in [
            ("~", changes.conflicts),
            ("+", changes.staged),
            ("!", changes.changed),
            ("?", changes.untracked),
        ] {
            if count > 0 {
                line.add(self.text(&format!(" {sign}{count}"), ink(Token::Change)));
            }
        }
        line
    }

    /// The path, shortened from the left until it fits in `most` cells.
    fn path(&self, most: usize) -> Path {
        let mut parts: Vec<Shown<'_>> = self.facts.folder.parts.iter().map(Shown::whole).collect();
        for at in 0..parts.len() {
            if cells(&parts) <= most {
                break;
            }
            if let Some(short) = &parts[at].part.short {
                parts[at].name = short;
            }
        }
        Path {
            cells: cells(&parts),
            text: self.folders(&parts),
        }
    }

    /// Only the last folder.
    fn last_folder(&self) -> Path {
        let parts = &self.facts.folder.parts;
        let last = parts.last().map(Shown::whole);
        let last = last.as_slice();
        Path {
            cells: cells(last),
            text: self.folders(last),
        }
    }

    fn folders(&self, parts: &[Shown<'_>]) -> Text {
        let mut line = Text::default();
        for (at, shown) in parts.iter().enumerate() {
            if at > 0 {
                line.add(self.text("/", MINE));
            }
            let token = if shown.name.len() < shown.part.name.len() {
                Token::Short
            } else if shown.part.anchor {
                Token::Anchor
            } else {
                Token::Mine
            };
            line.add(self.text(shown.name, Ink::new(token)));
        }
        line
    }

    /// The picture of a folder, in the classic layout.
    fn place(&self) -> Text {
        if !self.canvas.pictures {
            return Text::default();
        }
        let picture = match self.facts.folder.place {
            Place::Home => "\u{f015} ",
            Place::Locked => "\u{f023} ",
            Place::Open => "\u{f07c} ",
        };
        self.text(picture, MINE)
    }

    /// The path for the layouts that give it a small room: whole, shortened,
    /// or the last folder.
    fn small_path(&self, most: usize) -> Text {
        let path = self.path(most);
        if path.cells > most || (self.narrow() && path.cells > SHORT_PATH) {
            return self.small_folder(most);
        }
        path.text
    }

    /// The last folder, without its middle if it is too long.
    fn small_folder(&self, most: usize) -> Text {
        let last = self.last_folder();
        if last.cells > most {
            self.cut_folder(most)
        } else {
            last.text
        }
    }

    fn arrow(&self) -> Text {
        let failed = self.facts.failed.is_some();
        let ink = Ink::new(if failed { Token::Pale } else { Token::Mine });
        let mut line = match (self.facts.root, self.canvas.pictures) {
            (true, _) => self.text("#", ink.bold()),
            (false, true) => self.text("❯", ink),
            (false, false) => self.text(">", ink),
        };
        line.add(self.gap(1));
        line
    }

    fn past(&self) -> Text {
        let mut line = match (self.config.past, self.canvas.pictures) {
            (Past::Arrow, true) => Text::of("❯", MINE),
            (Past::Arrow, false) => Text::of(">", MINE),
            (Past::Dot, true) => Text::of("•", QUIET),
            (Past::Dot, false) => Text::of(".", QUIET),
            (Past::Time, _) => Text::clock(Ink::new(Token::Faint)),
            (Past::None, _) => Text::blank(1),
        };
        line.space(if self.config.past == Past::Arrow {
            1
        } else {
            2
        });
        if let Some(remote) = &self.facts.remote {
            line.push(remote, Ink::new(Token::Faint));
            line.space(2);
        }
        line
    }
}

/// The longest branch in the classic layout.
const BRANCH: usize = 32;
/// A path this long is left whole in a narrow terminal.
const SHORT_PATH: usize = 12;

struct Path {
    cells: usize,
    text: Text,
}

/// A folder and as much of its name as is shown.
#[derive(Clone, Copy)]
struct Shown<'a> {
    part: &'a Part,
    name: &'a str,
}

impl<'a> Shown<'a> {
    fn whole(part: &'a Part) -> Self {
        Self {
            part,
            name: &part.name,
        }
    }
}

fn cells(parts: &[Shown<'_>]) -> usize {
    let names: usize = parts.iter().map(|p| crate::text::width(p.name)).sum();
    names + parts.len().saturating_sub(1)
}

/// Pieces that yield, each with its turn: the lowest goes first.
struct Yielding {
    /// Turn, text, and what it shrinks to before going, if anything.
    pieces: Vec<(u8, Text, Option<Text>)>,
}

impl Yielding {
    /// Every step from all of them to only one.
    fn steps(mut self, pen: &Pen<'_>) -> Vec<Text> {
        let mut steps = Vec::new();
        loop {
            self.pieces.retain(|p| !p.1.is_empty());
            let whole = pen.join(self.pieces.iter().map(|p| p.1.clone()), GAP);
            if whole.is_empty() {
                return steps;
            }
            steps.push(whole);
            let Some(first) = self.pieces.iter_mut().min_by_key(|p| p.0) else {
                return steps;
            };
            first.1 = first.2.take().unwrap_or_default();
        }
    }
}

/// The turn in which each piece yields.
mod turn {
    pub const VPN: u8 = 1;
    pub const GIT: u8 = 2;
    pub const DIR: u8 = 3;
    pub const JOBS: u8 = 4;
    pub const RESULT: u8 = 5;
    pub const MACHINE: u8 = 6;
    pub const FALLEN: u8 = 7;
    pub const TARGET: u8 = 8;
}

impl Pen<'_> {
    fn tunnel_turn(&self) -> u8 {
        if self.fallen() {
            turn::FALLEN
        } else {
            turn::VPN
        }
    }
}

impl Pen<'_> {
    /// The last folder without its middle.
    fn cut_folder(&self, most: usize) -> Text {
        let last = self.facts.folder.parts.last();
        let name = last.map_or("", |p| p.name.as_str());
        self.text(&middle(name, most), Ink::new(Token::Anchor))
    }
}
