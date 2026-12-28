//! From the facts to the text. Nothing here asks the disk or the clock.
//!
//! There is one way to draw, and a [`Shape`] that says how: the layouts are
//! shapes with a name (`Layout::shape` in `nosh-config`).
//!
//! - [`blocks`]: a piece with its icon, its word and its color, and the pieces
//!   of a side together, whatever goes behind and between them.
//! - [`line`]: the line of the command, with everything in it or almost
//!   nothing.
//! - [`row`]: the line over it or under it, from side to side.
//! - [`mark`]: the ghost, `❯`, and what a past prompt shrinks to.
//!
//! What each piece says is in [`piece`](crate::piece).

pub(crate) mod blocks;
mod line;
mod mark;
mod row;

use crate::facts::{Canvas, Facts, Tunnel};
use crate::text::{Ink, Text};
use nosh_config::section::Commands;
use nosh_config::section::Typed;
use nosh_config::section::shape::{Charset, Fill, Gap, Icons, Rows, Shape, Sides, Sign};
use nosh_config::section::{
    Layout, Piece,
    piece::{Lists, Side},
};
use nosh_config::{Config, Depth, Mode, Style, Theme, Token};
use std::borrow::Cow;
use std::ops::Range;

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

    /// Where each piece is seen, with `used` cells of command: for who lets
    /// one point at them.
    pub fn places(&self, used: usize, canvas: &Canvas) -> Vec<Place> {
        let mut all = Vec::new();
        let mut add = |text: &Text, row: usize, from: usize| {
            all.extend(text.places().into_iter().map(|(piece, line, cells)| Place {
                piece,
                row: row + line,
                cells: from + cells.start..from + cells.end,
            }));
        };
        let above = self.above.as_ref().map_or(0, |text| text.lines().count());
        if let Some(text) = &self.above {
            add(text, 0, 0);
        }
        add(&self.left, above, 0);
        if let Some(right) = self.right_for(used, canvas) {
            let end = canvas.columns.saturating_sub(canvas.indent);
            add(right, above, end.saturating_sub(right.width()));
        }
        if let Some(text) = &self.below {
            add(text, above + 1, 0);
        }
        all
    }
}

/// Where a piece is seen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    pub piece: Piece,
    /// From the first line of the prompt.
    pub row: usize,
    pub cells: Range<usize>,
}

pub fn draw(facts: &Facts, config: &Config, theme: &Theme, canvas: &Canvas) -> Drawn {
    let marked = theme.palette.marked || config.line.commands == Commands::Marked;
    let pen = Pen::new(facts, config, theme, canvas, marked);
    let mut drawn = if canvas.columns < TINY {
        Drawn {
            left: pen.start(),
            ..Drawn::default()
        }
    } else {
        let (left, right) = line::draw(&pen);
        let row = (pen.shape.rows != Rows::One).then(|| row::draw(&pen));
        let (above, below) = match pen.shape.rows {
            Rows::Below => (None, row),
            _ => (Text::rows(pen.rule().into_iter().chain(row)), None),
        };
        Drawn {
            above,
            left,
            right,
            below,
            past: Text::default(),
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
        let pen = Pen::new(&facts, config, theme, canvas, theme.palette.marked);
        (pen.lead(), pen.arrow())
    };
    let (good, bad) = (end(None), end(Some(1)));
    let pictures =
        canvas.pictures && !matches!(config.prompt.charset, Charset::Unicode | Charset::Ascii);
    let ascii = !canvas.pictures || config.prompt.charset == Charset::Ascii;
    Rest {
        mark: [good.0, bad.0],
        dir: Text::of(if pictures { "\u{f07c} ~" } else { "~" }, MINE),
        arrow: [good.1, bad.1],
        result: Text::of(if ascii { "x @" } else { "× @" }, WRONG),
    }
}

pub(crate) const MINE: Ink = Ink::new(Token::Mine);
pub(crate) const THEIRS: Ink = Ink::new(Token::Accent).bold();
pub(crate) const WRONG: Ink = Ink::new(Token::Error).bold();
pub(crate) const QUIET: Ink = Ink::new(Token::Dim);

/// Where a piece is being drawn, and whether it has to be short.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Room {
    pub spot: Spot,
    /// Less than all of it: what it shrinks to before it goes.
    pub short: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    /// Before the command, with this many cells for what can be shortened.
    Before(usize),
    /// At the right of the command.
    Beside,
    /// In a line without the command.
    Row,
}

/// What everything is drawn with.
#[derive(Clone, Copy)]
pub struct Pen<'a> {
    pub facts: &'a Facts,
    pub config: &'a nosh_config::section::Prompt,
    pub canvas: Canvas,
    pub shape: Shape,
    /// What the font has, already settled.
    pub charset: Charset,
    theme: &'a Theme,
    /// The accent alone does not tell theirs from mine.
    marked: bool,
    /// The background everything is over.
    band: Option<Token>,
    /// What the pieces without anything between them hang from.
    thread: Gap,
    /// The backgrounds this terminal cannot have are drawn by their ends.
    hollow: bool,
    /// And the one from side to side leaves only its margins.
    bare: bool,
}

impl<'a> Pen<'a> {
    fn new(
        facts: &'a Facts,
        config: &'a Config,
        theme: &'a Theme,
        canvas: &Canvas,
        marked: bool,
    ) -> Self {
        let charset = match (config.prompt.charset, canvas.pictures) {
            (_, false) => Charset::Ascii,
            (Charset::Auto, true) => Charset::Nerd,
            (charset, true) => charset,
        };
        let mut shape = config.prompt.shape();
        // None of the sixteen colors is a quiet background in every terminal,
        // and without colors there is no background at all.
        let few =
            theme.palette.mode == Mode::Ansi || matches!(theme.depth, Depth::Ansi8 | Depth::Ansi16);
        let hollow = match shape.fill {
            Fill::Soft => few || theme.depth == Depth::None,
            Fill::Solid => theme.depth == Depth::None,
            Fill::None | Fill::Band => false,
        };
        // The console has always had its band without a color.
        let console = theme.depth == Depth::Ansi8 && charset == Charset::Ascii;
        let bare = shape.fill == Fill::Band && (few || theme.depth == Depth::None) && !console;
        if hollow || bare {
            shape.fill = Fill::None;
        }
        Self {
            facts,
            config: &config.prompt,
            canvas: *canvas,
            shape,
            charset,
            theme,
            marked,
            band: None,
            thread: Gap::Blank,
            hollow,
            bare,
        }
    }

    pub(crate) fn text(&self, text: &str, ink: Ink) -> Text {
        let ink = ink.on(self.band);
        // Who asks for ASCII gets nothing else; the names are as they are.
        if self.config.charset == Charset::Ascii && !text.is_ascii() {
            return Text::of(&text.chars().map(plain).collect::<String>(), ink);
        }
        Text::of(text, ink)
    }

    fn gap(&self, cells: usize) -> Text {
        match self.band {
            Some(_) => self.text(&" ".repeat(cells), MINE),
            None => Text::blank(cells),
        }
    }

    /// The first four layouts, with nothing in their settings that was not
    /// there then, give way in the order they always did.
    fn as_ever(&self) -> bool {
        let first = [Layout::Classic, Layout::Side, Layout::Above, Layout::Below];
        first.contains(&self.config.layout) && self.config.lists == Lists::default()
    }

    /// Whether a piece is one of the wanted ones.
    pub(crate) fn has(&self, piece: Piece) -> bool {
        self.config.wanted().contains(&piece)
    }

    pub(crate) fn narrow(&self) -> bool {
        self.canvas.columns < NARROW
    }

    /// The font has more than letters.
    pub(crate) fn pictures(&self) -> bool {
        self.charset != Charset::Ascii
    }

    /// The VPN of this target went away.
    pub(crate) fn fallen(&self) -> bool {
        matches!(self.facts.tunnel, Tunnel::Down(_)) && self.facts.target.is_some()
    }

    /// The cross of what went wrong.
    pub(crate) fn cross(&self) -> &'static str {
        if self.pictures() { "×" } else { "x" }
    }

    /// Joins the pieces that say something.
    pub(crate) fn join(&self, pieces: impl IntoIterator<Item = Text>, cells: usize) -> Text {
        let mut line = Text::default();
        for piece in pieces.into_iter().filter(|p| !p.is_empty()) {
            if !line.is_empty() {
                line.add(self.gap(cells));
            }
            line.add(piece);
        }
        line
    }

    /// Something of theirs, marked with a background when the color is not
    /// enough.
    pub(crate) fn theirs(&self, text: &str) -> Text {
        let alone = self.band.is_none() && !self.filled();
        if self.marked && alone {
            let ink = Ink::new(Token::Text).bold().on(Some(Token::AccentDim));
            Text::of(&format!(" {text} "), ink)
        } else {
            self.text(text, THEIRS)
        }
    }

    /// Each piece has a background of its own.
    fn filled(&self) -> bool {
        matches!(self.shape.fill, Fill::Soft | Fill::Solid)
    }

    /// `user@host`: always said, whatever the pieces are.
    pub(crate) fn remote(&self) -> Text {
        let remote = self.facts.remote.as_deref();
        remote.map_or_else(Text::default, |r| self.theirs(r))
    }

    /// Whether `❯` is before the command, all in one line: what is before it is
    /// read as part of the sentence.
    pub(crate) fn one_sentence(&self) -> bool {
        self.shape.rows == Rows::One && self.signed()
    }

    /// Whether there is a sign before the command.
    pub(crate) fn signed(&self) -> bool {
        self.shape.sign != Sign::None
    }

    /// What somebody has typed to be drawn.
    fn typed<'t>(&self, typed: &'t Typed, plain: &'t str) -> Cow<'t, str> {
        if self.pictures() {
            return Cow::Borrowed(typed.as_str());
        }
        with_ascii(typed.as_str(), plain)
    }

    /// A style of the settings over an ink.
    fn styled(&self, ink: Ink, style: Option<&String>) -> Ink {
        let style = style.and_then(|text| Style::parse(text, &self.theme.palette));
        style.map_or(ink, |style| ink.styled(style))
    }

    /// Whether a kind of icon is drawn at all.
    pub(crate) fn iconic(&self, needed: bool) -> bool {
        match self.shape.icons {
            Icons::None => false,
            Icons::Few => needed,
            Icons::Many => true,
        }
    }

    fn waits(&self, piece: Piece) -> bool {
        crate::piece::waits(self.config, piece)
    }

    /// The side a piece goes to.
    fn side(&self, piece: Piece) -> Side {
        let one = self.shape.rows == Rows::One;
        let side = self.config.side(piece).unwrap_or(match self.shape.sides {
            Sides::Split => crate::piece::kind(piece).side,
            Sides::Left => Side::Left,
            Sides::Right => Side::Right,
        });
        match side {
            // It comes and goes as one types, and the command cannot move.
            Side::Left | Side::Before if one && self.waits(piece) => Side::Right,
            Side::Before if self.waits(piece) => Side::Beside,
            Side::Beside if one => Side::Right,
            Side::Before if one => Side::Left,
            side => side,
        }
    }

    /// The wanted pieces of a side, in their order.
    fn pieces(&self, side: Side) -> impl Iterator<Item = Piece> + '_ {
        let there = |p: &Piece| !self.facts.hidden.contains(p);
        let all = self.config.wanted().into_iter().filter(there);
        all.filter(move |p| self.side(*p) == side)
    }
}

/// A sign where there is nothing but ASCII: as near as a typewriter goes, or
/// `plain`.
pub fn with_ascii<'t>(text: &'t str, plain: &'t str) -> Cow<'t, str> {
    if text.is_ascii() {
        return Cow::Borrowed(text);
    }
    let all: Option<String> = text.chars().map(typewriter).collect();
    all.map_or(Cow::Borrowed(plain), Cow::Owned)
}

/// What somebody may type between two pieces or before the command, with the
/// letters of a typewriter.
fn typewriter(c: char) -> Option<char> {
    Some(match c {
        '❯' | '›' | '»' | '→' | '➜' | '➤' | '▶' | '▸' | '⟩' | '\u{e0b0}' | '\u{e0b1}' => {
            '>'
        }
        '❮' | '‹' | '«' | '←' | '◀' | '◂' | '⟨' | '\u{e0b2}' | '\u{e0b3}' => '<',
        '┃' | '┆' | '┊' | '¦' | '❘' | '❙' | '▏' | '▌' => '|',
        '╱' | '⁄' | '\u{e0bb}' => '/',
        '╲' => '\\',
        '—' | '–' => '-',
        '●' | '∙' | '•' => '*',
        c => Some(plain(c)).filter(char::is_ascii)?,
    })
}

/// The signs of the prompt with the letters of a typewriter.
fn plain(c: char) -> char {
    match c {
        '↑' | '⇡' => '^',
        '↓' | '⇣' => 'v',
        '…' => '~',
        '×' => 'x',
        '•' => '*',
        '·' => '.',
        '─' => '-',
        '│' => '|',
        c => c,
    }
}
