//! Text with its colors, and the two ways it leaves here: as a zsh prompt and
//! as escape sequences.

use nosh_config::section::Piece;
use nosh_config::{Color, Depth, Rgb, Style, Theme, Token};
use std::fmt::Write;
use std::ops::Range;
use unicode_width::UnicodeWidthChar;

/// A color, settled by the theme at the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hue {
    Of(Token),
    /// One written in the settings.
    Is(Color),
    /// Black or white, what is read better over the background.
    Readable,
}

impl Hue {
    /// The color it is by itself.
    pub(crate) fn of(self, theme: &Theme) -> Color {
        self.color(theme, Color::Default)
    }

    fn color(self, theme: &Theme, on: Color) -> Color {
        match self {
            Self::Of(token) => theme.palette.color(token),
            Self::Is(color) => color,
            Self::Readable => readable(on),
        }
    }
}

fn readable(on: Color) -> Color {
    match on {
        Color::Default => Color::Default,
        // Of the sixteen, the ones that are dark in every terminal.
        Color::Index(0 | 1 | 4 | 5 | 8) => Color::Index(15),
        Color::Index(_) => Color::Index(0),
        Color::Rgb(rgb) => {
            let [dark, light] = [0x16181d, 0xfafafb].map(Rgb::from);
            Color::Rgb(if dark.contrast(rgb) >= light.contrast(rgb) {
                dark
            } else {
                light
            })
        }
    }
}

/// How some text looks. Colors are names: the theme settles them at the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ink {
    pub color: Hue,
    pub bold: bool,
    pub on: Option<Hue>,
}

impl Ink {
    pub const fn new(color: Token) -> Self {
        Self::of(Hue::Of(color))
    }

    pub const fn of(color: Hue) -> Self {
        Self {
            color,
            bold: false,
            on: None,
        }
    }

    pub const fn bold(self) -> Self {
        Self { bold: true, ..self }
    }

    pub const fn on(self, on: Option<Token>) -> Self {
        Self {
            on: match on {
                Some(token) => Some(Hue::Of(token)),
                None => None,
            },
            ..self
        }
    }

    /// With a style of the settings: what it does not say stays as it was.
    #[must_use]
    pub fn styled(mut self, style: Style) -> Self {
        if style.fg != Color::Default {
            self.color = Hue::Is(style.fg);
        }
        if style.bg != Color::Default {
            self.on = Some(Hue::Is(style.bg));
        }
        self.bold |= style.bold;
        self
    }

    fn style(self, theme: &Theme) -> Style {
        let bg = self
            .on
            .map_or(Color::Default, |hue| hue.color(theme, Color::Default));
        // Of the sixteen, the one that will be seen.
        let seen = match theme.depth {
            Depth::Ansi8 | Depth::Ansi16 => bg.at(theme.depth),
            _ => bg,
        };
        Style {
            fg: self.color.color(theme, seen),
            bg,
            bold: self.bold,
            ..Style::default()
        }
    }
}

/// The time of the clock, which zsh writes each time it draws the prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    Day,
    DaySeconds,
    Half,
    HalfSeconds,
}

impl Clock {
    /// What zsh is told, and an example as wide as it is.
    fn says(self) -> (&'static str, &'static str) {
        match self {
            Self::Day => ("%D{%H:%M}", "14:32"),
            Self::DaySeconds => ("%D{%H:%M:%S}", "14:32:07"),
            Self::Half => ("%D{%I:%M}", "02:32"),
            Self::HalfSeconds => ("%D{%I:%M:%S}", "02:32:07"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Bit {
    text: String,
    /// `None`: blanks, with nothing to color.
    ink: Option<Ink>,
    /// `text` is an example of it.
    clock: Option<Clock>,
    /// The piece that says it, for who has to know where each one is.
    piece: Option<Piece>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Text {
    bits: Vec<Bit>,
}

impl Text {
    pub fn of(text: &str, ink: Ink) -> Self {
        let mut line = Self::default();
        line.push(text, ink);
        line
    }

    pub fn blank(cells: usize) -> Self {
        let mut line = Self::default();
        line.space(cells);
        line
    }

    /// The time of the clock, to be known when it is drawn.
    pub fn clock(clock: Clock, ink: Ink) -> Self {
        Self {
            bits: vec![Bit {
                text: clock.says().1.to_owned(),
                ink: Some(ink),
                clock: Some(clock),
                piece: None,
            }],
        }
    }

    /// Adds text, without what could move the cursor or fool the eye: names
    /// of folders and branches are written by anybody.
    pub fn push(&mut self, text: &str, ink: Ink) {
        if text.is_empty() {
            return;
        }
        let text = text.chars().map(tame);
        match self.bits.last_mut() {
            Some(last) if last.ink == Some(ink) && last.clock.is_none() && last.piece.is_none() => {
                last.text.extend(text);
            }
            _ => self.bits.push(Bit {
                text: text.collect(),
                ink: Some(ink),
                clock: None,
                piece: None,
            }),
        }
    }

    /// Some lines, one under another.
    pub fn rows(lines: impl IntoIterator<Item = Self>) -> Option<Self> {
        lines.into_iter().reduce(|mut all, line| {
            all.bits.push(Bit {
                text: "\n".to_owned(),
                ink: None,
                clock: None,
                piece: None,
            });
            all.add(line);
            all
        })
    }

    /// Each of its lines, for who draws them apart.
    pub fn lines(&self) -> impl Iterator<Item = Self> + '_ {
        let all = self.bits.split(|bit| bit.text == "\n");
        all.map(|bits| Self {
            bits: bits.to_vec(),
        })
    }

    pub fn space(&mut self, cells: usize) {
        if cells > 0 {
            self.bits.push(Bit {
                text: " ".repeat(cells),
                ink: None,
                clock: None,
                piece: None,
            });
        }
    }

    /// The same, all of it said by a piece.
    #[must_use]
    pub(crate) fn said_by(mut self, piece: Option<Piece>) -> Self {
        for bit in &mut self.bits {
            bit.piece = piece;
        }
        self
    }

    /// The cells each piece takes, in the order they are in: the line, counted
    /// from the first, and where it starts and ends in it.
    pub fn places(&self) -> Vec<(Piece, usize, Range<usize>)> {
        let mut all: Vec<(Piece, usize, Range<usize>)> = Vec::new();
        let (mut line, mut at) = (0, 0);
        for bit in &self.bits {
            if bit.text == "\n" {
                (line, at) = (line + 1, 0);
                continue;
            }
            let end = at + width(&bit.text);
            if let Some(piece) = bit.piece {
                match all.last_mut() {
                    Some(last) if (last.0, last.1) == (piece, line) => last.2.end = end,
                    _ => all.push((piece, line, at..end)),
                }
            }
            at = end;
        }
        all
    }

    pub fn add(&mut self, other: Self) {
        self.bits.extend(other.bits);
    }

    /// The same over a background, blanks too.
    #[must_use]
    pub fn over(mut self, on: Hue) -> Self {
        for bit in &mut self.bits {
            let ink = bit.ink.unwrap_or(Ink::new(Token::Text));
            bit.ink = Some(Ink {
                on: Some(on),
                ..ink
            });
        }
        self
    }

    /// The same in one color. What was bold stays so.
    #[must_use]
    pub fn all_in(mut self, color: Hue) -> Self {
        for ink in self.bits.iter_mut().filter_map(|b| b.ink.as_mut()) {
            ink.color = color;
        }
        self
    }

    /// The same with a style of the settings: what the style does not say
    /// stays as it was.
    #[must_use]
    pub fn styled(mut self, style: Style) -> Self {
        for ink in self.bits.iter_mut().filter_map(|b| b.ink.as_mut()) {
            *ink = ink.styled(style);
        }
        self
    }

    /// [`Text::styled`] only where it has a color; `None` if nowhere.
    pub(crate) fn partly(&self, color: Hue, style: Style) -> Option<Self> {
        let mut all = self.clone();
        let mut some = false;
        for ink in all.bits.iter_mut().filter_map(|b| b.ink.as_mut()) {
            if ink.color == color {
                *ink = ink.styled(style);
                some = true;
            }
        }
        some.then_some(all)
    }

    pub fn is_empty(&self) -> bool {
        self.bits.is_empty()
    }

    /// Of the widest of its lines.
    pub fn width(&self) -> usize {
        let lines = self.bits.split(|bit| bit.text == "\n");
        let cells = |bits: &[Bit]| bits.iter().map(|b| width(&b.text)).sum();
        lines.map(cells).max().unwrap_or(0)
    }

    /// Without colors.
    pub fn plain(&self) -> String {
        self.bits.iter().map(|b| b.text.as_str()).collect()
    }

    /// Piece by piece, for whoever draws it: each one with its style, and
    /// the blanks between them without any.
    pub fn runs<'a>(&'a self, theme: &'a Theme) -> impl Iterator<Item = (&'a str, Style)> {
        self.bits.iter().map(|bit| {
            let style = bit.ink.map(|ink| ink.style(theme));
            (bit.text.as_str(), style.unwrap_or_default())
        })
    }

    /// As escape sequences.
    pub fn ansi(&self, theme: &Theme) -> String {
        let mut out = String::new();
        for bit in &self.bits {
            match bit.ink {
                Some(ink) => {
                    out.push_str(&ink.style(theme).sgr(theme.depth));
                    out.push_str(&bit.text);
                    out.push_str("\x1b[0m");
                }
                None => out.push_str(&bit.text),
            }
        }
        out
    }

    /// As a prompt of zsh. `wide`: the shell counts characters; one that
    /// counts bytes is told how many cells each drawing takes.
    ///
    /// It says the same with `prompt_subst` on and off: nothing in it can be
    /// taken for a variable or a command.
    pub fn zsh(&self, theme: &Theme, wide: bool) -> String {
        let mut out = String::new();
        let mut now = Style::default();
        for bit in &self.bits {
            let next = match bit.ink {
                Some(ink) => ink.style(theme),
                // Blanks have no letters to color, only a background to drop.
                None => Style {
                    bg: Color::Default,
                    ..now
                },
            };
            change(&mut out, now, next, theme);
            now = next;
            match bit.clock {
                Some(clock) => out.push_str(clock.says().0),
                None => escape(&mut out, &bit.text, wide),
            }
        }
        change(&mut out, now, Style::default(), theme);
        out
    }
}

fn change(out: &mut String, from: Style, to: Style, theme: &Theme) {
    if from.bold && !to.bold {
        out.push_str("%b");
    }
    for (was, is, on, off) in [(from.fg, to.fg, 'F', 'f'), (from.bg, to.bg, 'K', 'k')] {
        if was == is {
            continue;
        }
        match is.at(theme.depth) {
            Color::Default if was.at(theme.depth) == Color::Default => {}
            Color::Default => {
                let _ = write!(out, "%{off}");
            }
            Color::Index(index) => {
                let _ = write!(out, "%{on}{{{index}}}");
            }
            Color::Rgb(rgb) => {
                let _ = write!(out, "%{on}{{{rgb}}}");
            }
        }
    }
    if to.bold && !from.bold {
        out.push_str("%B");
    }
}

/// Text that says itself in a prompt.
pub fn escape(out: &mut String, text: &str, wide: bool) {
    for c in text.chars() {
        match c {
            '%' => out.push_str("%%"),
            // Followed by nothing that means something.
            '$' => out.push_str("$%{%}"),
            '\\' => out.push_str("\\%{%}"),
            '`' => out.push('\''),
            c if !wide && !c.is_ascii() => {
                let _ = write!(out, "%{}{{{c}%}}", c.width().unwrap_or(1));
            }
            c => out.push(c),
        }
    }
}

fn tame(c: char) -> char {
    let invisible = matches!(
        c,
        '\u{ad}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'
    );
    if c.is_control() || invisible { '?' } else { c }
}

pub fn width(text: &str) -> usize {
    text.chars().map(|c| c.width().unwrap_or(0)).sum()
}

/// The first and the last of a long name, `most` cells in all.
pub fn middle(text: &str, most: usize) -> String {
    let count = text.chars().count();
    if count <= most {
        return text.to_owned();
    }
    let head = most.saturating_sub(1).div_ceil(2);
    let tail = most.saturating_sub(1) / 2;
    let start: String = text.chars().take(head).collect();
    let end: String = text.chars().skip(count - tail).collect();
    format!("{start}…{end}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use nosh_config::{Config, Mode};

    fn theme(depth: Depth) -> Theme {
        Theme::new(&Config::default(), Mode::Dark, depth)
    }

    const MINE: Ink = Ink::new(Token::Mine);

    #[test]
    fn a_prompt_only_says_what_changes() {
        let theme = theme(Depth::True);
        let mut text = Text::of("a", MINE);
        text.push("b", MINE);
        text.space(1);
        text.push("c", MINE.bold());
        text.push("d", Ink::new(Token::Text).on(Some(Token::Box)));
        assert_eq!(
            text.zsh(&theme, true),
            "%F{#60a5fa}ab %Bc%b%F{#dce2ec}%K{#2a2d35}d%f%k"
        );
        assert_eq!(text.width(), 5);
        let runs: Vec<_> = text.runs(&theme).map(|(t, s)| (t, s.bold)).collect();
        assert_eq!(
            runs,
            [("ab", false), (" ", false), ("c", true), ("d", false)]
        );
    }

    #[test]
    fn names_cannot_do_anything() {
        let theme = theme(Depth::None);
        let text = Text::of("100%$(id)`id`\\\x1b[2J\u{202e}x", MINE);
        assert_eq!(text.zsh(&theme, true), "100%%$%{%}(id)'id'\\%{%}?[2J?x");
    }

    #[test]
    fn a_shell_that_counts_bytes_is_told_the_width() {
        let theme = theme(Depth::Ansi256);
        let text = Text::of("❯ año 漢", MINE);
        assert_eq!(text.zsh(&theme, false), "%F{75}%1{❯%} a%1{ñ%}o %2{漢%}%f");
        assert_eq!(text.width(), 8);
    }

    #[test]
    fn some_lines_are_as_wide_as_the_widest() {
        let one = |text: &str| Text::of(text, MINE);
        assert_eq!(Text::rows([]), None);
        let text = Text::rows([one("abc"), one("abcde")]).unwrap();
        assert_eq!(text.width(), 5);
        assert_eq!(
            text.zsh(&theme(Depth::True), true),
            "%F{#60a5fa}abc\nabcde%f"
        );
        let lines: Vec<String> = text.lines().map(|line| line.plain()).collect();
        assert_eq!(lines, ["abc", "abcde"]);
    }

    #[test]
    fn long_names_lose_the_middle() {
        assert_eq!(middle("main", 32), "main");
        assert_eq!(middle("abcdefghij", 7), "abc…hij");
        assert_eq!(middle("abcdefghij", 6), "abc…ij");
    }
}
