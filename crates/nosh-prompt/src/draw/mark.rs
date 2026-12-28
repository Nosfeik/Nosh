//! What is not a piece: the mark, the jobs, `❯`, the frame, and what a past
//! prompt shrinks to.

use super::{MINE, Pen, QUIET};
use crate::text::{Clock, Ink, Text};
use nosh_config::Token;
use nosh_config::section::shape::{Charset, Frame, Rows, Sign};
use nosh_config::section::{Mark, Past, Piece, piece::Side};
use std::borrow::Cow;

impl Pen<'_> {
    fn wrong(&self) -> bool {
        !self.canvas.sample && (self.facts.failed.is_some() || self.fallen())
    }

    /// The accent, or the color of an error after one.
    fn mood(&self) -> Ink {
        Ink::new(if self.wrong() {
            Token::Error
        } else {
            Token::Accent
        })
    }

    /// Two cells: the drawings of the font are wider than one.
    pub(super) fn mark(&self) -> Text {
        let mark = match (self.config.mark, self.charset) {
            (_, Charset::Ascii) => Mark::None,
            // No other font has the logos.
            (Mark::Logo, Charset::Unicode) => Mark::None,
            (mark, _) => mark,
        };
        match mark {
            Mark::Ghost => {
                let shape = match self.charset {
                    Charset::Unicode => "ᗣ ",
                    // It had another place, and there was only this one: that
                    // the tunnel fell, its color says.
                    Charset::Nerd2 => "\u{f79f} ",
                    _ if self.fallen() => "\u{f165c} ",
                    _ if self.facts.root => "\u{f02a0} ",
                    _ => "\u{f165d} ",
                };
                self.text(shape, self.mood())
            }
            Mark::Logo => {
                let logo = format!("{} ", self.canvas.logo);
                self.text(&logo, Ink::new(Token::Accent))
            }
            Mark::None => {
                let sign = match (self.facts.root, self.pictures()) {
                    (true, _) => "# ",
                    (false, true) => "› ",
                    (false, false) => "> ",
                };
                self.text(sign, self.mood().bold())
            }
        }
    }

    fn is_ghost(&self) -> bool {
        self.config.mark == Mark::Ghost && self.pictures()
    }

    /// The mark, and what goes stuck to it.
    pub(super) fn start(&self) -> Text {
        let mut line = self.mark();
        if self.is_ghost() {
            line.add(self.jobs());
        }
        line.add(self.gap(1));
        line
    }

    /// Whether there is a mark: with `❯` before the command nothing has to
    /// take its place.
    pub(super) fn has_mark(&self) -> bool {
        !self.signed() || self.config.mark != Mark::None && self.pictures()
    }

    /// What the line of the command starts with, when all goes in it. In a
    /// container, with the logo, the box is its mark.
    pub(super) fn lead(&self) -> Text {
        if !self.has_mark() {
            return Text::default();
        }
        let boxed = !self.canvas.sample
            && self.one_sentence()
            && self.config.mark == Mark::Logo
            && self.facts.container.is_some()
            && self.has(Piece::Machine)
            && self.side(Piece::Machine) == Side::Left;
        match self.charset {
            Charset::Nerd | Charset::Nerd2 if boxed => self.text("\u{f1b2} ", MINE),
            _ => self.start(),
        }
    }

    /// A dot for each job behind, unless there is a piece that says them. It
    /// is looked for among the ones that are wanted, whether it has something
    /// to say or not: the dots coming back would move the command.
    pub(super) fn jobs(&self) -> Text {
        if self.config.wanted().iter().any(|p| p.name() == "jobs") {
            return Text::default();
        }
        let dot = if self.pictures() { "•" } else { "." };
        let text = match self.facts.jobs {
            n @ 0..=3 => dot.repeat(n),
            n => format!("{dot}{n}"),
        };
        self.text(&text, Ink::new(Token::Accent))
    }

    /// Without the ghost, the dots go at the right.
    pub(super) fn loose_jobs(&self) -> Text {
        if self.is_ghost() {
            Text::default()
        } else {
            self.jobs()
        }
    }

    /// The sign before the command and a blank: `❯`, or what somebody typed;
    /// for root, `#` or theirs.
    pub(super) fn arrow(&self) -> Text {
        let color = self.config.sign_color.as_ref();
        let own = color.is_some() || matches!(self.shape.sign, Sign::Typed(_));
        let failed = self.facts.failed.is_some() && !self.canvas.sample;
        let ink = match (failed, own) {
            (false, _) => self.styled(MINE, color),
            (true, true) => Ink::new(Token::Error),
            // Nosh's own is beside the ghost, which has that color already.
            (true, false) => Ink::new(Token::Pale),
        };
        let mut line = match (self.facts.root, &self.config.sign_root) {
            (true, Some(typed)) => self.text(&self.typed(typed, "#"), ink.bold()),
            (true, None) => self.text("#", ink.bold()),
            (false, _) => self.text(&self.sign(), ink),
        };
        line.add(self.gap(1));
        line
    }

    fn sign(&self) -> Cow<'_, str> {
        match &self.shape.sign {
            Sign::Typed(typed) => self.typed(typed, ">"),
            _ => Cow::Borrowed([">", "❯"][usize::from(self.pictures())]),
        }
    }

    /// What holds the lines together, at the start of one: the first or the
    /// second. Empty without a frame.
    pub(super) fn left_frame(&self, first: bool) -> Text {
        let ink = Ink::new(Token::Frame);
        match (self.shape.frame, self.pictures()) {
            (Frame::Rail, true) => {
                let mut line = self.text("▌", self.mood());
                line.add(self.gap(1));
                line
            }
            (Frame::Rail, false) => self.text("| ", self.mood()),
            // Of one line, there is nothing to hold.
            _ if self.shape.rows == Rows::One => Text::default(),
            (Frame::Left | Frame::Both, true) => self.text(if first { "╭─ " } else { "╰─ " }, ink),
            (Frame::Left | Frame::Both, false) => self.text("+- ", ink),
            _ => Text::default(),
        }
    }

    /// The line over the prompt, from side to side. Under the command there is
    /// no room for it: the line that goes there is written from the first one.
    pub(super) fn rule(&self) -> Option<Text> {
        if self.shape.frame != Frame::Rule || self.shape.rows == Rows::Below {
            return None;
        }
        let line = if self.pictures() { "─" } else { "-" };
        let line = line.repeat(self.canvas.columns);
        Some(Text::of(&line, Ink::new(Token::Frame)))
    }

    /// The right frame when a line comes all the way to it.
    pub(super) fn right_corner(&self, first: bool) -> Text {
        let mut frame = self.right_frame(first).plain();
        if let Some(rest) = frame.strip_prefix(' ') {
            frame = format!("{}{rest}", if self.pictures() { '─' } else { '-' });
        }
        self.text(&frame, Ink::new(Token::Frame))
    }

    pub(super) fn right_frame(&self, first: bool) -> Text {
        let ink = Ink::new(Token::Frame);
        match (self.shape.frame, self.pictures()) {
            _ if self.shape.rows == Rows::One => Text::default(),
            (Frame::Right | Frame::Both, true) => self.text(if first { " ─╮" } else { " ─╯" }, ink),
            (Frame::Right | Frame::Both, false) => self.text(" -+", ink),
            _ => Text::default(),
        }
    }

    pub(super) fn past(&self) -> Text {
        let mut line = match (self.config.past, self.pictures()) {
            (Past::Arrow, _) => Text::of(
                &self.sign(),
                self.styled(MINE, self.config.sign_color.as_ref()),
            ),
            (Past::Dot, true) => Text::of("•", QUIET),
            (Past::Dot, false) => Text::of(".", QUIET),
            (Past::Time, _) => Text::clock(Clock::Day, Ink::new(Token::Faint)),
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
