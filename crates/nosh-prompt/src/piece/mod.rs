//! The pieces of the prompt. Each one is data and one function, a [`Kind`] in
//! a file of its own:
//!
//! 1. `piece/<name>.rs`, with its `KIND` and a test of what it says.
//! 2. A line in `pieces!`, in `crates/nosh-config/src/section/piece.rs`.
//!
//! The settings, the drawing in every layout, the configurators and `nosh
//! config check` know it from there.

mod around;
mod later;

pub use around::{Around, Files, Here};
pub use later::{Known, Later};

use crate::draw::{Pen, Room};
use crate::text::{Clock, Text};
use nosh_config::section::piece::{PIECES, Side};
use nosh_config::section::shape::Charset;
use nosh_config::section::{Piece, Prompt};
use nosh_config::{File, Problem, Token};
use std::collections::BTreeMap;
use std::time::Duration;

macro_rules! listed {
    ($($variant:ident $name:ident;)*) => {
        $(mod $name;)*

        /// In the order of [`Piece`].
        const KINDS: &[&Kind] = &[$(&$name::KIND,)*];
    };
}

nosh_config::pieces!(listed);

/// What a piece is.
pub fn kind(piece: Piece) -> &'static Kind {
    KINDS[piece as usize]
}

/// The commands a piece waits for: it is there only while the line being typed
/// runs one of them.
pub fn with(config: &Prompt, piece: Piece) -> Vec<&str> {
    let own = config.of(piece).and_then(|own| own.list("with"));
    own.unwrap_or_else(|| kind(piece).with.to_vec())
}

/// The variables of the shell a piece reads: its own, and the one the settings
/// name in its option `var`, unless that one is a secret.
pub fn vars(config: &Prompt, piece: Piece) -> Vec<&str> {
    let kind = kind(piece);
    let named = || config.of(piece)?.get("var").filter(|name| shareable(name));
    let named = kind.options.iter().any(|o| o.name == "var").then(named);
    kind.vars.iter().copied().chain(named.flatten()).collect()
}

/// Whether a name is one of a variable, and not of one with a secret.
fn shareable(name: &str) -> bool {
    let good = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let secret = ["SECRET", "TOKEN", "PASS", "KEY", "HASH"];
    let upper = name.to_uppercase();
    !name.is_empty() && name.chars().all(good) && !secret.iter().any(|s| upper.contains(s))
}

/// Whether a piece comes and goes with what is being typed.
pub fn waits(config: &Prompt, piece: Piece) -> bool {
    !with(config, piece).is_empty()
}

/// The folders, or the files that have to be near, for a piece to be there.
pub fn inside(config: &Prompt, piece: Piece) -> Vec<&str> {
    let own = config.of(piece).and_then(|own| own.list("inside"));
    own.unwrap_or_else(|| kind(piece).inside.to_vec())
}

/// What a piece is, whatever it says now.
pub struct Kind {
    /// As the configurators call it, in Spanish and in English.
    pub title: [&'static str; 2],
    pub group: Group,
    pub cost: Cost,
    pub does: Does,
    pub icon: Icon,
    pub tones: Tones,
    /// Where it goes in a layout with two sides.
    pub side: Side,
    /// When room is short, the lowest goes first. The folder has 30.
    pub turn: u8,
    /// The same in a line without the command. `None`: it never goes.
    pub row: Option<u8>,
    /// Its turn, at least, while something is wrong.
    pub stays: u8,
    /// The word before it with `words = "many"`, in Spanish and in English.
    pub word: [&'static str; 2],
    /// Only while the line being typed runs one of these.
    pub with: &'static [&'static str],
    /// Only inside of these: folders (`~/work`), or files looked for here and
    /// in the folders above (`Cargo.toml`).
    pub inside: &'static [&'static str],
    /// The variables of the shell it reads. Never one with a secret: their
    /// values are sent to the daemon.
    pub vars: &'static [&'static str],
    /// Its own keys in `[piece.<name>]`.
    pub options: &'static [Opt],
    /// What it says in the configurators: something it does say with nothing
    /// else in the settings. None for one that says what it is told to.
    pub sample: &'static str,
    /// How it is when it says that.
    pub sampled: State,
}

impl Kind {
    /// For each piece to say only what it has of its own.
    pub const NEW: Self = Self {
        title: ["", ""],
        group: Group::System,
        cost: Cost::Free,
        does: Does::Find(|_| None),
        icon: Icon::new(""),
        tones: Tones::new(Token::Mine),
        side: Side::Right,
        turn: 15,
        row: Some(15),
        stays: 70,
        word: ["", ""],
        with: &[],
        inside: &[],
        vars: &[],
        options: &[],
        sample: "",
        sampled: State::Normal,
    };

    /// It says what it is told to, and nothing else.
    fn waits_for_a_text(&self) -> bool {
        self.sample.is_empty() && matches!(self.does, Does::Find(_))
    }
}

/// How the configurators put them together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Group {
    /// Where one is, and how the last command ended.
    Shell,
    System,
    Git,
    Language,
    Cloud,
    Tool,
    /// The work of a pentester.
    Work,
}

/// What it takes to know what a piece says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cost {
    /// The shell has said it, or the daemon knows it already. Asked at every
    /// prompt.
    Free,
    /// It reads a file or looks for one, through [`Around`], which remembers
    /// them. Asked at every prompt, never on a disk that may not answer.
    File,
    /// Anything that can take longer. It is worked out away from the prompt,
    /// which says what was known and is sent again if that changes.
    Slow {
        /// How long an answer is good for the same folder and variables.
        trust: Duration,
    },
}

/// The function of a piece.
pub enum Does {
    /// Finds out what to say. It is drawn as all the others.
    Find(fn(&Around) -> Option<Said>),
    /// Draws itself from [`Facts`](crate::Facts), for the few with more than
    /// one color or that shrink letter by letter.
    Draw(fn(&Pen<'_>, Room) -> (State, Text)),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum State {
    #[default]
    Normal,
    /// Worth a look.
    Attention,
    Wrong,
    /// Something of the target's, not of this machine.
    Theirs,
}

/// What a piece has found out.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Said {
    pub state: State,
    pub text: String,
    /// What it shrinks to before it goes.
    pub short: Option<String>,
    /// The time, instead of the text.
    pub clock: Option<Clock>,
    /// A drawing for what it says now, instead of its own.
    pub icon: Option<Icon>,
}

impl Said {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    pub fn clock(clock: Clock) -> Self {
        Self {
            clock: Some(clock),
            ..Self::default()
        }
    }

    #[must_use]
    pub fn state(self, state: State) -> Self {
        Self { state, ..self }
    }

    #[must_use]
    pub fn short(self, text: impl Into<String>) -> Self {
        Self {
            short: Some(text.into()),
            ..self
        }
    }
}

/// The drawing before a piece, in each set of characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Icon {
    nerd: &'static str,
    nerd2: &'static str,
    unicode: &'static str,
    ascii: &'static str,
    /// The letters in the place of the drawing, in Spanish and in English, when
    /// they are not the name of something.
    word: [&'static str; 2],
    /// Without it the text does not say what it is: it is there also with
    /// `icons = "few"`, and with `"none"` there are letters in its place.
    pub needed: bool,
}

impl Icon {
    pub const fn new(nerd: &'static str) -> Self {
        Self {
            nerd,
            nerd2: nerd,
            unicode: "",
            ascii: "",
            word: ["", ""],
            needed: false,
        }
    }

    /// Where it was in the Nerd Fonts of before version 3, if it moved: the
    /// drawings from U+F0001 on.
    #[must_use]
    pub const fn before(self, nerd2: &'static str) -> Self {
        Self { nerd2, ..self }
    }

    /// Without a Nerd Font, and in the console.
    #[must_use]
    pub const fn plain(self, unicode: &'static str, ascii: &'static str) -> Self {
        Self {
            unicode,
            ascii,
            ..self
        }
    }

    /// Where there is no drawing, these letters: in Spanish and in English.
    #[must_use]
    pub const fn called(self, word: [&'static str; 2]) -> Self {
        Self { word, ..self }
    }

    #[must_use]
    pub const fn needed(self) -> Self {
        Self {
            needed: true,
            ..self
        }
    }

    pub fn of(&self, charset: Charset, english: bool) -> &'static str {
        let word = self.word[usize::from(english)];
        match charset {
            Charset::Auto | Charset::Nerd => self.nerd,
            Charset::Nerd2 => self.nerd2,
            Charset::Unicode if self.unicode.is_empty() => word,
            Charset::Unicode => self.unicode,
            Charset::Ascii if word.is_empty() => self.ascii,
            Charset::Ascii => word,
        }
    }
}

/// The color of each state, by its name in the palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tones {
    pub normal: Token,
    pub attention: Token,
    /// What is behind it with `fill = "solid"` while all is well: a color its
    /// neighbors do not have.
    pub fill: Token,
}

impl Tones {
    pub const fn new(normal: Token) -> Self {
        Self {
            normal,
            attention: Token::Change,
            fill: normal,
        }
    }

    #[must_use]
    pub const fn fill(self, fill: Token) -> Self {
        Self { fill, ..self }
    }

    #[must_use]
    pub const fn attention(self, attention: Token) -> Self {
        Self { attention, ..self }
    }

    pub const fn of(&self, state: State) -> Token {
        match state {
            State::Normal => self.normal,
            State::Attention => self.attention,
            State::Wrong => Token::Error,
            State::Theirs => Token::Accent,
        }
    }
}

/// A key of a piece's own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Opt {
    pub name: &'static str,
    /// As the configurators call it, in Spanish and in English.
    pub title: [&'static str; 2],
    pub takes: Takes,
    /// Its value when nobody says it.
    pub usual: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Takes {
    /// `true` or `false`.
    Flag,
    /// Up to this one.
    Number(u32),
    Names(&'static [&'static str]),
    Text,
}

impl Opt {
    pub const fn new(
        name: &'static str,
        title: [&'static str; 2],
        takes: Takes,
        usual: &'static str,
    ) -> Self {
        Self {
            name,
            title,
            takes,
            usual,
        }
    }

    pub fn accepts(&self, text: &str) -> bool {
        match self.takes {
            Takes::Flag => matches!(text, "true" | "false"),
            Takes::Number(most) => text.parse::<u32>().is_ok_and(|n| n <= most),
            Takes::Names(names) => names.contains(&text),
            Takes::Text => true,
        }
    }
}

/// What each piece that finds it out says when it has something to say, for
/// who draws a prompt that is not of any shell.
pub fn samples() -> BTreeMap<Piece, Said> {
    let all = PIECES.iter().map(|p| (p.1, kind(p.1)));
    all.filter(|(_, kind)| matches!(kind.does, Does::Find(_)) && !kind.sample.is_empty())
        .map(|(piece, kind)| (piece, Said::new(kind.sample).state(kind.sampled)))
        .collect()
}

/// What the settings tell a piece to say, for the ones that only say that:
/// some words, or the name of the variable or of the file they come from.
pub fn told(config: &Prompt, piece: Piece) -> Option<Said> {
    let own = config
        .of(piece)
        .filter(|_| kind(piece).waits_for_a_text())?;
    let texts = kind(piece)
        .options
        .iter()
        .filter(|o| o.takes == Takes::Text);
    let mut said = texts.filter_map(|o| Some((o.name, own.get(o.name)?.trim())));
    let (name, text) = said.find(|(_, text)| !text.is_empty())?;
    let sign = if name == "var" { "$" } else { "" };
    Some(Said::new(format!("{sign}{text}")))
}

/// Whether a piece has nothing to say, wherever one is, until it is told what.
pub fn lacks(config: &Prompt, piece: Piece) -> bool {
    kind(piece).waits_for_a_text() && told(config, piece).is_none()
}

/// What the settings say of the pieces that no piece understands. The rest of
/// the file is checked when it is read.
pub fn check(file: &File) -> Vec<Problem> {
    let mut problems = Vec::new();
    for (piece, own) in &file.config().prompt.own {
        let icons = crate::draw::blocks::ICONS;
        for (key, text) in own.options().filter(|(key, _)| !key.starts_with(icons)) {
            let known = kind(*piece).options.iter().find(|o| o.name == key);
            let reason = match known {
                None => "la pieza no tiene esta opción",
                Some(option) if !option.accepts(text) => "valor inválido",
                Some(_) => continue,
            };
            problems.push(file.problem(&["piece", piece.name(), key], reason));
        }
    }
    problems
}

#[cfg(test)]
mod samples;

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn every_piece_is_whole() {
        for (name, piece) in PIECES {
            let kind = kind(*piece);
            assert!(kind.title.iter().all(|t| !t.is_empty()), "{name}: title");
            let told = kind.options.iter().any(|o| o.takes == Takes::Text);
            assert!(!kind.waits_for_a_text() || told, "{name}: sample");
            for option in kind.options {
                assert!(option.accepts(option.usual), "{name}.{}", option.name);
            }
            // The shell sends their values.
            for var in kind.vars {
                let secret = ["SECRET", "TOKEN", "PASS", "KEY"];
                assert!(!secret.iter().any(|s| var.contains(s)), "{name}: {var}");
            }
            // Beside the text there is only what a terminal has.
            for english in [false, true] {
                let letters = kind.icon.of(Charset::Ascii, english);
                assert!(letters.is_ascii(), "{name}: icon");
            }
        }
    }

    #[test]
    fn the_options_are_checked() {
        let text = "[piece.time]\nseconds = \"many\"\nhours = 12\nplaid = 1\n";
        let file = File::of(Path::new("/nowhere/config.toml"), text).unwrap();
        assert_eq!(file.problems(), []);
        let said: Vec<String> = check(&file).iter().map(ToString::to_string).collect();
        assert_eq!(
            said,
            [
                "4: piece.time.plaid: la pieza no tiene esta opción",
                "2: piece.time.seconds: valor inválido",
            ]
        );
    }
}
