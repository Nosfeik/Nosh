//! Text with its colors, and the two ways it leaves here: as a zsh prompt and
//! as escape sequences.

use nosh_config::{Color, Style, Theme, Token};
use std::fmt::Write;
use unicode_width::UnicodeWidthChar;

/// How some text looks. Colors are names: the theme settles them at the end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ink {
    pub color: Token,
    pub bold: bool,
    pub on: Option<Token>,
}

impl Ink {
    pub const fn new(color: Token) -> Self {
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
        Self { on, ..self }
    }

    fn style(self, theme: &Theme) -> Style {
        let color = |token| theme.palette.color(token);
        Style {
            fg: color(self.color),
            bg: self.on.map_or(Color::Default, color),
            bold: self.bold,
            ..Style::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Bit {
    text: String,
    /// `None`: blanks, with nothing to color.
    ink: Option<Ink>,
    /// The time, which zsh writes when it is drawn. `text` is an example.
    clock: bool,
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
    pub fn clock(ink: Ink) -> Self {
        Self {
            bits: vec![Bit {
                text: "14:32".to_owned(),
                ink: Some(ink),
                clock: true,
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
            Some(last) if last.ink == Some(ink) && !last.clock => last.text.extend(text),
            _ => self.bits.push(Bit {
                text: text.collect(),
                ink: Some(ink),
                clock: false,
            }),
        }
    }

    pub fn space(&mut self, cells: usize) {
        if cells > 0 {
            self.bits.push(Bit {
                text: " ".repeat(cells),
                ink: None,
                clock: false,
            });
        }
    }

    pub fn add(&mut self, other: Self) {
        self.bits.extend(other.bits);
    }

    pub fn is_empty(&self) -> bool {
        self.bits.is_empty()
    }

    pub fn width(&self) -> usize {
        self.bits.iter().map(|b| width(&b.text)).sum()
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
            if bit.clock {
                out.push_str("%D{%H:%M}");
            } else {
                escape(&mut out, &bit.text, wide);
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
    use nosh_config::{Config, Depth, Mode};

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
    fn long_names_lose_the_middle() {
        assert_eq!(middle("main", 32), "main");
        assert_eq!(middle("abcdefghij", 7), "abc…hij");
        assert_eq!(middle("abcdefghij", 6), "abc…ij");
    }
}
