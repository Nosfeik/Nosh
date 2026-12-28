//! A short text that somebody types instead of choosing one of the names: what
//! goes between two pieces, the sign before the command.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// Up to [`Typed::CELLS`] cells of text, which zsh and the terminal count the
/// same way.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Typed {
    bytes: [u8; MOST],
    len: u8,
}

/// Three cells of any alphabet, with a few accents over each letter.
const MOST: usize = 31;

impl Typed {
    /// The widest there is.
    pub const CELLS: usize = 3;

    /// `Err`: why it cannot be.
    pub fn new(text: &str) -> Result<Self, &'static str> {
        // It only says that the drawing before it goes in color, and takes a
        // cell in some terminals and none in others.
        let text: String = text.chars().filter(|c| *c != '\u{fe0f}').collect();
        if text.trim().is_empty() {
            return Err("está vacío");
        }
        // Neither a drawing made of several, which a terminal without it
        // draws one by one, nor an accent over what is before.
        let cells = |c: char| c.width().unwrap_or(0);
        let joined = |c: char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}' | '\u{ad}');
        if text.chars().any(|c| c.is_control() || joined(c)) {
            return Err("tiene algo que no se ve o que une varios dibujos");
        }
        if text.chars().next().is_none_or(|c| cells(c) == 0) {
            return Err("empieza con algo que va encima de otra letra");
        }
        let wide: usize = text.chars().map(cells).sum();
        if wide > Self::CELLS {
            return Err("no es un nombre, y como texto pasa de tres celdas");
        }
        if wide != text.width() {
            return Err("no todas las terminales lo dibujan del mismo ancho");
        }
        let mut bytes = [0; MOST];
        let Some(room) = bytes.get_mut(..text.len()) else {
            return Err("tiene demasiados acentos");
        };
        room.copy_from_slice(text.as_bytes());
        Ok(Self {
            bytes,
            len: u8::try_from(text.len()).unwrap_or(0),
        })
    }

    pub fn as_str(&self) -> &str {
        let whole = self.bytes.get(..usize::from(self.len)).unwrap_or_default();
        std::str::from_utf8(whole).unwrap_or_default()
    }
}

impl std::fmt::Debug for Typed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.as_str().fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_counted_in_cells() {
        for text in [
            ">",
            "❯",
            "λ",
            "::",
            " | ",
            "→",
            "漢",
            "漢a",
            "⚡",
            "e\u{301}e\u{301}e\u{301}",
            "\u{e0b0}",
        ] {
            let typed = Typed::new(text);
            assert_eq!(typed.as_ref().map(Typed::as_str), Ok(text), "{text}");
        }
        for text in [
            "",
            "  ",
            "<<<<",
            "漢字",
            "⚡⚡",
            "a\tb",
            "a\u{200b}",
            "\u{301}a",
            "👩\u{200d}💻",
            "👍🏽",
            "\x1b[1",
            &format!("e{}", "\u{301}".repeat(20)),
        ] {
            assert!(Typed::new(text).is_err(), "{text:?}");
        }
        // A heart in color takes one cell or two, and one without it only one.
        assert_eq!(Typed::new("❤\u{fe0f}").unwrap().as_str(), "❤");
    }
}
