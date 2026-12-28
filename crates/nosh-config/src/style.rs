//! A style: colors and the few attributes zsh's line editor knows (bold,
//! underline and standout; it has no italic and no faint).

use crate::{Accent, ErrorHue, Mine, Mode, Palette, Rgb, Token};

/// How many colors the terminal shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Depth {
    None,
    /// The Linux console and other old ones.
    Ansi8,
    Ansi16,
    Ansi256,
    #[default]
    True,
}

impl Depth {
    /// What the shell says in `depth`: `0`, `8`, `16`, `256` or `24`.
    pub fn parse(text: &str) -> Self {
        match text {
            "0" => Self::None,
            "8" => Self::Ansi8,
            "16" => Self::Ansi16,
            "256" => Self::Ansi256,
            _ => Self::True,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Color {
    #[default]
    Default,
    Index(u8),
    Rgb(Rgb),
}

impl Color {
    /// The closest there is in a terminal with that many.
    pub fn at(self, depth: Depth) -> Self {
        match (self, depth) {
            (_, Depth::None) => Self::Default,
            (Self::Rgb(rgb), Depth::Ansi256) => Self::Index(rgb.index()),
            (Self::Rgb(rgb), Depth::Ansi16) => Self::Index(rgb.ansi()),
            (Self::Rgb(rgb), Depth::Ansi8) => Self::Index(rgb.ansi()).at(depth),
            // Without the bright ones: gray is left as plain text.
            (Self::Index(7 | 8), Depth::Ansi8) => Self::Default,
            (Self::Index(i @ 9..=15), Depth::Ansi8) => Self::Index(i - 8),
            (color, _) => color,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Style {
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub underline: bool,
    pub standout: bool,
}

impl Style {
    /// Reads `accent bold`, `fg=#ffb454,underline`, `bg=236`: words separated
    /// by blanks or commas, each one a color (a name of the palette, `#rgb`,
    /// `#rrggbb`, 0 to 255, or a color's name in zsh) or an attribute.
    pub fn parse(text: &str, palette: &Palette) -> Option<Self> {
        let mut style = Self::default();
        let words = text
            .split([' ', ',', '\t'])
            .filter(|w| !w.is_empty() && *w != "none");
        for word in words {
            match word {
                "bold" => style.bold = true,
                "underline" => style.underline = true,
                "standout" => style.standout = true,
                _ => match word.strip_prefix("bg=") {
                    Some(color) => style.bg = color_of(color, palette)?,
                    None => {
                        let color = word.strip_prefix("fg=").unwrap_or(word);
                        style.fg = color_of(color, palette)?;
                    }
                },
            }
        }
        Some(style)
    }

    /// Why a text of the settings is not one.
    pub(crate) const INVALID: &str = "no es un color de la paleta ni uno como #ff8800";

    /// Whether [`Style::parse`] would take it.
    pub fn valid(text: &str) -> bool {
        let palette = Palette::new(Mode::Ansi, Accent::Nosbar, Mine::Auto, ErrorHue::Auto);
        Self::parse(text, &palette).is_some()
    }

    /// The way `region_highlight` wants it; `none` for no style at all.
    pub fn zsh(&self, depth: Depth) -> String {
        let mut out = String::new();
        let mut add = |text: &str| {
            if !out.is_empty() {
                out.push(',');
            }
            out.push_str(text);
        };
        for (name, color) in [("fg", self.fg), ("bg", self.bg)] {
            match color.at(depth) {
                Color::Default => {}
                Color::Index(index) => add(&format!("{name}={index}")),
                Color::Rgb(rgb) => add(&format!("{name}={rgb}")),
            }
        }
        for (name, on) in [
            ("bold", self.bold),
            ("underline", self.underline),
            ("standout", self.standout),
        ] {
            if on {
                add(name);
            }
        }
        if out.is_empty() {
            out.push_str("none");
        }
        out
    }

    /// The escape sequence that starts it, for what nosh draws by itself.
    pub fn sgr(&self, depth: Depth) -> String {
        let mut codes = vec!["0".to_owned()];
        for (name, on) in [
            ("1", self.bold),
            ("4", self.underline),
            ("7", self.standout),
        ] {
            if on {
                codes.push(name.to_owned());
            }
        }
        for (base, color) in [(30, self.fg), (40, self.bg)] {
            match color.at(depth) {
                Color::Default => {}
                Color::Index(i @ 0..=7) => codes.push((base + u16::from(i)).to_string()),
                Color::Index(i @ 8..=15) => codes.push((base + 52 + u16::from(i)).to_string()),
                Color::Index(i) => codes.push(format!("{};5;{i}", base + 8)),
                Color::Rgb(Rgb { r, g, b }) => {
                    codes.push(format!("{};2;{r};{g};{b}", base + 8));
                }
            }
        }
        format!("\x1b[{}m", codes.join(";"))
    }
}

fn color_of(text: &str, palette: &Palette) -> Option<Color> {
    if let Some(token) = Token::parse(text) {
        return Some(palette.color(token));
    }
    if let Some(rgb) = Rgb::parse(text) {
        return Some(Color::Rgb(rgb));
    }
    const NAMES: [&str; 8] = [
        "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
    ];
    match NAMES.iter().position(|n| *n == text) {
        Some(index) => Some(Color::Index(index as u8)),
        None if text == "default" => Some(Color::Default),
        None => text.parse().ok().map(Color::Index),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette(mode: Mode) -> Palette {
        Palette::new(mode, Accent::Nosbar, Mine::Auto, ErrorHue::Auto)
    }

    #[test]
    fn styles_are_read_in_both_spellings() {
        let dark = palette(Mode::Dark);
        let style = Style::parse("accent bold", &dark).unwrap();
        assert_eq!(style.zsh(Depth::True), "fg=#f75e7d,bold");
        let style = Style::parse("fg=#abc,bg=236,underline", &dark).unwrap();
        assert_eq!(style.zsh(Depth::True), "fg=#aabbcc,bg=236,underline");
        let style = Style::parse("text bg=box", &dark).unwrap();
        assert_eq!(style.zsh(Depth::True), "fg=#dce2ec,bg=#2a2d35");
        assert_eq!(Style::parse("none", &dark), Some(Style::default()));
        assert_eq!(Style::default().zsh(Depth::True), "none");
        for wrong in ["blod", "#12", "300", "fg=", "#gggggg", "#ñññ"] {
            assert_eq!(Style::parse(wrong, &dark), None, "{wrong}");
        }
    }

    #[test]
    fn fewer_colors_get_the_closest() {
        let style = Style::parse("#ff5470 bold", &palette(Mode::Dark)).unwrap();
        assert_eq!(style.zsh(Depth::Ansi256), "fg=203,bold");
        assert_eq!(style.zsh(Depth::Ansi16), "fg=1,bold");
        assert_eq!(style.zsh(Depth::None), "bold");
        assert_eq!(Rgb::from(0x8f8f8f).index(), 246);
        let ansi = palette(Mode::Ansi);
        let style = Style::parse("mine", &ansi).unwrap();
        assert_eq!(style.zsh(Depth::True), "fg=4");
        assert_eq!(style.sgr(Depth::True), "\x1b[0;34m");
        let anchor = Style::parse("anchor", &ansi).unwrap();
        assert_eq!(anchor.sgr(Depth::True), "\x1b[0;94m");
        assert_eq!(anchor.zsh(Depth::Ansi8), "fg=4");
    }
}
