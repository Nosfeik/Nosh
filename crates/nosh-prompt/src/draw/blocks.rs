//! A piece with all it is seen with, and the pieces of a side together.

use super::{Pen, QUIET, Room, Spot};
use crate::facts::{Head, Tunnel};
use crate::piece::{Does, Icon, Kind, Said, State, kind};
use crate::text::{Hue, Ink, Text};
use nosh_config::section::piece::fits;
use nosh_config::section::shape::{Charset, Ends, Fill, Gap, Joint};
use nosh_config::section::{Own, Piece};
use nosh_config::{Color, Depth, Style, Token};
use std::borrow::Cow;

/// A piece already drawn, and what decides what is behind it.
#[derive(Debug, Clone)]
pub(super) struct Block {
    pub piece: Option<Piece>,
    pub text: Text,
    state: State,
    /// What is behind it with `fill = "solid"`.
    fill: Hue,
    /// Its turn, if it is not the one of its kind.
    turn: Option<u8>,
    /// The style somebody has given to it.
    chosen: Option<Style>,
}

/// The icons by what a piece says: `[piece.dir.icons]`.
pub(crate) const ICONS: &str = "icons.";

/// Which way a side looks: its joints point away from the edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Facing {
    Right,
    Left,
}

impl Block {
    /// Something that is not a piece.
    pub fn loose(text: Text, token: Token) -> Self {
        Self {
            piece: None,
            text,
            state: State::Normal,
            fill: Hue::Of(token),
            turn: None,
            chosen: None,
        }
    }

    /// The address of the tunnel where somebody has put it by hand: it is worth
    /// more than what is there by itself, and goes just before the branch.
    fn asked_for(self, pen: &Pen<'_>) -> Self {
        let by_hand = self.piece == Some(Piece::Vpn) && pen.config.side(Piece::Vpn).is_some();
        Self {
            turn: (by_hand && !pen.narrow()).then_some(BEFORE_BRANCH),
            ..self
        }
    }

    /// Who one is over SSH, when no piece says it.
    pub fn remote(text: Text) -> Self {
        Self {
            state: State::Theirs,
            ..Self::loose(text, Token::Accent)
        }
    }

    /// The turn in which it goes when room is short: beside the command, or
    /// in a line without it, where some never do. What is wrong goes after all
    /// that only informs, whatever their turns are; with it, the few that say
    /// whose machine this is.
    pub fn turn(&self, row: bool) -> Option<u8> {
        let Some(piece) = self.piece else {
            return (!row).then_some(JOBS);
        };
        let kind = kind(piece);
        let turn = if row { kind.row? } else { kind.turn };
        Some(match self.state {
            State::Wrong => LAST + turn.max(kind.stays),
            _ if kind.row.is_none() => LAST + turn,
            _ => self.turn.unwrap_or(turn),
        })
    }

    pub fn wrong(&self) -> bool {
        self.state == State::Wrong
    }
}

/// Below these columns, a background does not take three cells to fade away.
const ROOMY: usize = 100;

const ACCENT: Hue = Hue::Of(Token::Accent);

/// Every turn is under this one.
pub(super) const LAST: u8 = 100;
/// The branch has 20.
const BEFORE_BRANCH: u8 = 19;
/// The turn of the jobs.
const JOBS: u8 = 40;

impl Pen<'_> {
    /// A piece in a place, if it has something to say.
    pub(super) fn block(&self, piece: Piece, room: Room) -> Option<Block> {
        let kind = kind(piece);
        let (state, text) = match kind.does {
            Does::Draw(draw) => draw(self, room),
            Does::Find(_) => {
                let said = self.facts.said.get(&piece)?;
                (said.state, self.said(piece, kind, said, room))
            }
        };
        if text.is_empty() {
            return None;
        }
        let own = self.config.of(piece);
        let mut style = own.and_then(|own| self.style(piece, own, state, &text));
        let mut line = self.word(kind, own);
        line.add(match style {
            Some(style) => text.styled(style),
            None => {
                // One with something to be seen, as a branch with changes, has
                // its own color in the rest of what it says.
                let color = own.filter(|_| state == State::Attention);
                let color = color.and_then(|own| own.get("color"));
                let color = color.and_then(|text| Style::parse(text, &self.theme.palette));
                let part = color.and_then(|color| text.partly(Hue::Of(kind.tones.normal), color));
                style = color.filter(|_| part.is_some());
                part.unwrap_or(text)
            }
        });
        let fill = match style.map(|s| (s.bg, s.fg)) {
            Some((bg, _)) if bg != Color::Default => Hue::Is(bg),
            Some((_, fg)) if fg != Color::Default => Hue::Is(fg),
            _ if state == State::Normal => Hue::Of(kind.tones.fill),
            _ => Hue::Of(kind.tones.of(state)),
        };
        let block = Block {
            piece: Some(piece),
            text: line,
            state,
            fill,
            turn: None,
            chosen: style.filter(|s| (s.fg, s.bg) != (Color::Default, Color::Default)),
        };
        Some(block.asked_for(self))
    }

    /// Its icon and its text, for the pieces that do not draw themselves.
    fn said(&self, piece: Piece, kind: &Kind, said: &Said, room: Room) -> Text {
        let ink = Ink::new(kind.tones.of(said.state));
        let ink = if said.state == State::Wrong {
            ink.bold()
        } else {
            ink
        };
        let mut line = self.icon(piece, said.icon.unwrap_or(kind.icon), ink);
        let short = said.short.as_deref().filter(|_| room.short);
        let text = short.unwrap_or(&said.text);
        line.add(match said.clock {
            Some(clock) => Text::clock(clock, ink.on(self.band)),
            None if said.state == State::Theirs => self.theirs(text),
            None => self.text(text, ink),
        });
        line
    }

    /// The icon of a piece and a blank, or nothing: what the settings say of
    /// it goes first.
    pub(crate) fn icon(&self, piece: Piece, icon: Icon, ink: Ink) -> Text {
        let own = self.config.of(piece);
        let own = own.and_then(|own| self.icon_like(piece, own).or_else(|| own.get("icon")));
        let text = match own {
            Some(own) => own,
            None if self.iconic(icon.needed) => icon.of(self.charset, self.canvas.english),
            // Something has to say what it is.
            None if icon.needed => icon.of(Charset::Ascii, self.canvas.english),
            None => "",
        };
        if text.is_empty() {
            return Text::default();
        }
        self.text(&format!("{text} "), ink)
    }

    /// The one of its class: `icons."~/clients/*" = "X"`, the longest pattern
    /// that fits what the piece is about, as the colors of `like`.
    fn icon_like<'o>(&self, piece: Piece, own: &'o Own) -> Option<&'o str> {
        let mut icons = own
            .options()
            .filter_map(|(key, icon)| Some((key.strip_prefix(ICONS)?, icon)))
            .peekable();
        icons.peek()?;
        let value = self.value(piece, &Text::default());
        icons
            .filter(|(pattern, _)| fits(pattern, &value))
            .max_by_key(|(pattern, _)| pattern.len())
            .map(|(_, icon)| icon)
    }

    fn word(&self, kind: &Kind, own: Option<&Own>) -> Text {
        let word = match own.and_then(|own| own.get("word")) {
            Some(word) => word,
            None if self.shape.words => kind.word[usize::from(self.canvas.english)],
            None => "",
        };
        if word.is_empty() {
            return Text::default();
        }
        self.text(&format!("{word} "), QUIET)
    }

    /// The style the settings give to what a piece says now.
    fn style(&self, piece: Piece, own: &Own, state: State, text: &Text) -> Option<Style> {
        if own.is_empty() {
            return None;
        }
        let of_state = match state {
            State::Normal | State::Theirs => None,
            State::Attention => own.get("attention"),
            State::Wrong => own.get("wrong"),
        };
        let normal = matches!(state, State::Normal | State::Theirs);
        let style = own
            .like(&self.value(piece, text))
            .or(of_state)
            .or_else(|| own.get("color").filter(|_| normal))?;
        Style::parse(style, &self.theme.palette)
    }

    /// What `like` is compared with: the whole of what the piece is about, not
    /// what it is shortened to.
    fn value(&self, piece: Piece, text: &Text) -> String {
        let facts = self.facts;
        match piece {
            Piece::Dir => {
                let names = facts.folder.parts.iter().map(|p| p.name.as_str());
                names.collect::<Vec<_>>().join("/")
            }
            Piece::Git => match facts.git.as_ref().map(|g| &g.head) {
                Some(Head::Branch(name) | Head::Commit(name)) => name.clone(),
                None => String::new(),
            },
            Piece::Target => facts.target.clone().unwrap_or_default(),
            Piece::Vpn => match &facts.tunnel {
                Tunnel::Up(text) | Tunnel::Down(text) => text.clone(),
                Tunnel::None => String::new(),
            },
            Piece::Machine if text.is_empty() => {
                let name = facts.remote.as_ref().or(facts.container.as_ref());
                name.cloned().unwrap_or_default()
            }
            _ => match facts.said.get(&piece) {
                Some(said) => said.text.clone(),
                None => text.plain(),
            },
        }
    }

    // ------------------------------------------------------------ together

    /// The pieces of a side. `cells`: the air between two without anything
    /// behind them.
    pub(super) fn train(&self, blocks: &[Block], facing: Facing, cells: usize) -> Text {
        if self.filled() {
            return self.filled_train(blocks, facing);
        }
        let ink = Ink::new(Token::Frame);
        let sign = self.styled(ink, self.config.joint_color.as_ref());
        let islands = self.hollow && self.shape.joint == Joint::Space;
        let mut line = Text::default();
        for block in blocks {
            if !line.is_empty() {
                line.add(match (self.outline(facing).as_ref(), self.thread) {
                    ("", _) if islands => self.gap(1),
                    ("", Gap::Dots) => self.text([" . ", " · "][self.drawn()], ink),
                    ("", Gap::Line) => self.text([" -- ", " ── "][self.drawn()], ink),
                    ("", Gap::Blank) => self.gap(cells),
                    (text, _) => self.text(&format!(" {text} "), sign),
                });
            }
            let text = block.text.clone().said_by(block.piece);
            if islands {
                let [start, end] = self.shell();
                line.add(self.text(start, ink));
                line.add(text);
                line.add(self.text(end, ink));
            } else {
                line.add(text);
            }
        }
        line
    }

    /// The ends of an island without a background.
    fn shell(&self) -> [&'static str; 2] {
        match (self.shape.ends, self.nerd()) {
            (Ends::Round, true) => ["\u{e0b7}", "\u{e0b5}"],
            (Ends::Point, true) => ["\u{e0b3}", "\u{e0b1}"],
            (Ends::Slant, true) => ["\u{e0bb}", "\u{e0bb}"],
            (Ends::Round, false) => ["(", ")"],
            (Ends::Point, false) => ["<", ">"],
            (Ends::Slant, false) => ["/", "/"],
            (Ends::Flat | Ends::Fade, _) => ["[", "]"],
        }
    }

    fn filled_train(&self, blocks: &[Block], facing: Facing) -> Text {
        let islands = self.shape.joint == Joint::Space;
        let mut line = Text::default();
        let mut last: Option<Hue> = None;
        for block in blocks {
            let hue = self.unlike(last, block);
            match last {
                Some(before) if islands => {
                    self.edge(&mut line, self.end(), before);
                    line.space(1);
                    self.edge(&mut line, self.beginning(), hue);
                }
                Some(before) => line.add(self.seam(before, hue, facing)),
                None => self.edge(&mut line, self.beginning(), hue),
            }
            let solid = self.shape.fill == Fill::Solid || block.state == State::Wrong;
            // What somebody has said of the text and of what is behind it.
            let [fg, bg] = block.chosen.map_or([false; 2], |own| {
                [own.fg, own.bg].map(|color| color != Color::Default)
            });
            let text = if fg && (bg || !solid) {
                block.text.clone()
            } else if solid || bg {
                block.text.clone().all_in(Hue::Readable)
            } else if block.state == State::Theirs {
                block.text.clone().all_in(Hue::Of(Token::AccentStrong))
            } else {
                block.text.clone()
            };
            // The ends of an island are air enough.
            let air = usize::from(!islands || self.beginning().is_empty());
            let mut whole = Text::blank(air);
            whole.add(text);
            whole.space(air);
            line.add(whole.over(hue).said_by(block.piece));
            last = Some(hue);
        }
        if let Some(hue) = last {
            self.edge(&mut line, self.end(), hue);
        }
        line
    }

    /// The background of a piece after another: with a color for each one, two
    /// that say the same kind of thing would be taken for a single one.
    fn unlike(&self, last: Option<Hue>, block: &Block) -> Hue {
        let hue = self.behind(block);
        let seen = |hue: Hue| hue.of(self.theme).at(self.theme.depth);
        let quiet = matches!(block.state, State::Normal | State::Attention);
        let same = last.is_some_and(|last| seen(last) == seen(hue));
        if self.shape.fill != Fill::Solid || !quiet || !same || block.chosen.is_some() {
            return hue;
        }
        let others = [Token::Soft, Token::String].map(Hue::Of);
        let other = others.into_iter().find(|other| {
            let color = seen(*other);
            color != Color::Default && color != seen(hue)
        });
        other.unwrap_or(hue)
    }

    /// The background of a piece.
    fn behind(&self, block: &Block) -> Hue {
        let text = self.theme.palette.color(Token::Text);
        let own = block.chosen.map_or(Color::Default, |own| own.bg);
        let hue = match (self.shape.fill, block.state) {
            // The one somebody has said, whatever it is.
            _ if own != Color::Default => Hue::Is(own),
            (Fill::Solid, _) if block.chosen.is_some() => block.fill,
            // The accent is nearly mine: another hue says it is theirs, the
            // one it has in the command line.
            (Fill::Solid, State::Theirs) if self.marked && block.fill == ACCENT => {
                Hue::Of(Token::Theirs)
            }
            // A role without a color of its own is black, or white.
            (Fill::Solid, State::Normal | State::Attention)
                if text != Color::Default && block.fill.of(self.theme) == text =>
            {
                Hue::Of(Token::Change)
            }
            (Fill::Solid, _) | (_, State::Wrong) => block.fill,
            (_, State::Theirs) => Hue::Of(Token::AccentDim),
            _ => Hue::Of(Token::Box),
        };
        // A gray of the palette may not be among the terminal's own.
        let depth = self.theme.depth;
        match (hue.of(self.theme).at(depth), depth) {
            (Color::Default, Depth::Ansi8) => Hue::Is(Color::Index(4)),
            (Color::Default, _) => Hue::Is(Color::Index(7)),
            _ => hue,
        }
    }

    /// The edge of a background, drawn with its color over the terminal's.
    fn edge(&self, line: &mut Text, shape: &str, hue: Hue) {
        line.push(shape, Ink::of(hue));
    }

    /// Between two backgrounds that touch.
    ///
    /// One that is a sign ends the piece before it, and is written over its
    /// background, whatever comes after.
    fn seam(&self, before: Hue, after: Hue, facing: Facing) -> Text {
        let seen = |hue: Hue| hue.of(self.theme).at(self.theme.depth);
        if self.shape.joint.is_sign() || seen(before) == seen(after) {
            let loud = self.shape.joint.is_sign() && seen(before) != seen(Hue::Of(Token::Box));
            let ink = Ink::of(if self.shape.fill == Fill::Solid || loud {
                Hue::Readable
            } else {
                Hue::Of(Token::Frame)
            });
            let ink = Ink {
                on: Some(before),
                ..ink
            };
            let ink = self.styled(ink, self.config.joint_color.as_ref());
            return Text::of(&self.outline(facing), ink);
        }
        let shape = self.solid(facing);
        let (color, on) = match facing {
            Facing::Right => (before, after),
            Facing::Left => (after, before),
        };
        Text::of(
            shape,
            Ink {
                on: Some(on),
                ..Ink::of(color)
            },
        )
    }

    // ------------------------------------------------------------ shapes

    /// The place of what a font can draw in a pair with its ASCII.
    fn drawn(&self) -> usize {
        usize::from(self.pictures())
    }

    fn nerd(&self) -> bool {
        matches!(self.charset, Charset::Nerd | Charset::Nerd2)
    }

    /// One background going into the next.
    fn solid(&self, facing: Facing) -> &'static str {
        if !self.nerd() {
            return "";
        }
        match (self.shape.joint, facing) {
            (Joint::Point, Facing::Right) => "\u{e0b0}",
            (Joint::Point, Facing::Left) => "\u{e0b2}",
            (Joint::Round, Facing::Right) => "\u{e0b4}",
            (Joint::Round, Facing::Left) => "\u{e0b6}",
            (Joint::Slant, Facing::Right) => "\u{e0bc}",
            (Joint::Slant, Facing::Left) => "\u{e0ba}",
            _ => "",
        }
    }

    /// Between two texts, or two backgrounds that are the same.
    fn outline(&self, facing: Facing) -> Cow<'_, str> {
        let nerd = self.nerd();
        let pictures = self.pictures();
        if let Joint::Typed(typed) = &self.shape.joint {
            return self.typed(typed, "|");
        }
        Cow::Borrowed(match (self.shape.joint, facing) {
            (Joint::Space, _) => "",
            (Joint::Dot, _) => ["-", "·"][usize::from(pictures)],
            (Joint::Slash, _) => "/",
            (Joint::Bar | Joint::Flat, _) => ["|", "│"][usize::from(pictures)],
            (Joint::Point, Facing::Right) if nerd => "\u{e0b1}",
            (Joint::Point, Facing::Left) if nerd => "\u{e0b3}",
            (Joint::Round, Facing::Right) if nerd => "\u{e0b5}",
            (Joint::Round, Facing::Left) if nerd => "\u{e0b7}",
            (Joint::Slant, _) if nerd => "\u{e0bb}",
            (Joint::Point, Facing::Right) => [">", "›"][usize::from(pictures)],
            (Joint::Point, Facing::Left) => ["<", "‹"][usize::from(pictures)],
            (Joint::Slant, _) => ["/", "╱"][usize::from(pictures)],
            (Joint::Round, _) => ["|", "│"][usize::from(pictures)],
            (Joint::Typed(_), _) => "",
        })
    }

    /// How a background starts.
    pub(super) fn beginning(&self) -> &'static str {
        match (self.shape.ends, self.nerd()) {
            (Ends::Flat, _) => "",
            _ if !self.pictures() => "",
            (Ends::Fade, _) if self.canvas.columns < ROOMY => "▒",
            (Ends::Fade, _) => "░▒▓",
            (_, false) => "▐",
            (Ends::Point, _) => "\u{e0b2}",
            (Ends::Round, _) => "\u{e0b6}",
            (Ends::Slant, _) => "\u{e0ba}",
        }
    }

    /// And how it ends.
    pub(super) fn end(&self) -> &'static str {
        match (self.shape.ends, self.nerd()) {
            (Ends::Flat, _) => "",
            _ if !self.pictures() => "",
            (Ends::Fade, _) if self.canvas.columns < ROOMY => "▒",
            (Ends::Fade, _) => "▓▒░",
            (_, false) => "▌",
            (Ends::Point, _) => "\u{e0b0}",
            (Ends::Round, _) => "\u{e0b4}",
            (Ends::Slant, _) => "\u{e0bc}",
        }
    }
}

impl Room {
    pub(super) const fn whole(spot: Spot) -> Self {
        Self { spot, short: false }
    }

    pub(super) const fn short(spot: Spot) -> Self {
        Self { spot, short: true }
    }
}
