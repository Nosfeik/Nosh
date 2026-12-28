//! What a terminal writes: rows with escape sequences in, and their letters
//! drawn as kitty draws them.

use crate::canvas::Canvas;
use crate::fonts::{Cell, Fonts, fills};
use crate::look::{Tones, indexed};
use nosh_config::{Color, Rgb};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Glyph {
    pub c: char,
    pub fg: Color,
    pub bg: Color,
    pub bold: bool,
    pub underline: bool,
    pub standout: bool,
}

impl Glyph {
    /// Nothing is seen in it.
    pub fn blank(&self) -> bool {
        self.c == ' ' && self.bg == Color::Default && !self.standout
    }
}

pub const BLANK: Glyph = Glyph {
    c: ' ',
    fg: Color::Default,
    bg: Color::Default,
    bold: false,
    underline: false,
    standout: false,
};

/// The characters of a row, with what the escape sequences before each one
/// say.
pub fn read(row: &str) -> Vec<Glyph> {
    let mut out = Vec::new();
    let mut now = BLANK;
    let mut chars = row.chars();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(Glyph { c, ..now });
            continue;
        }
        if chars.next() != Some('[') {
            continue;
        }
        let codes: String = chars.by_ref().take_while(|c| *c != 'm').collect();
        let codes: Vec<u8> = codes.split(';').map(|n| n.parse().unwrap_or(0)).collect();
        style(&codes, &mut now);
    }
    out
}

fn style(codes: &[u8], now: &mut Glyph) {
    let mut codes = codes.iter().copied();
    while let Some(code) = codes.next() {
        match code {
            0 => *now = BLANK,
            1 => now.bold = true,
            22 => now.bold = false,
            4 => now.underline = true,
            24 => now.underline = false,
            7 => now.standout = true,
            27 => now.standout = false,
            30..=37 => now.fg = Color::Index(code - 30),
            90..=97 => now.fg = Color::Index(code - 82),
            40..=47 => now.bg = Color::Index(code - 40),
            100..=107 => now.bg = Color::Index(code - 92),
            39 => now.fg = Color::Default,
            49 => now.bg = Color::Default,
            38 | 48 => {
                let color = match codes.next() {
                    Some(5) => codes.next().map(Color::Index),
                    Some(2) => {
                        let mut part = || codes.next().unwrap_or(0);
                        let (r, g, b) = (part(), part(), part());
                        Some(Color::Rgb(Rgb { r, g, b }))
                    }
                    _ => None,
                };
                let place = if code == 38 { &mut now.fg } else { &mut now.bg };
                *place = color.unwrap_or(Color::Default);
            }
            _ => {}
        }
    }
}

/// Draws some letters with their first cell at a place, in pixels.
pub fn write(
    canvas: &mut Canvas<'_>,
    fonts: &mut Fonts,
    row: &[Glyph],
    cell: Cell,
    (x, y): (i32, i32),
    tones: &Tones,
) {
    let at = |n: usize| x + n as i32 * cell.width;
    let color = |color: Color, own: Rgb| match color {
        Color::Default => own,
        Color::Index(index) => indexed(index, tones),
        Color::Rgb(rgb) => rgb,
    };
    let inks = |glyph: &Glyph| {
        let (fg, bg) = (
            color(glyph.fg, tones.letter),
            color(glyph.bg, tones.terminal),
        );
        if glyph.standout { (bg, fg) } else { (fg, bg) }
    };
    // Every background first: a drawing is wider than its cell.
    for (n, glyph) in row.iter().enumerate() {
        if glyph.bg != Color::Default || glyph.standout {
            canvas.block(at(n), y, cell.width, cell.height, inks(glyph).1);
        }
    }
    let thick = (cell.size / 13.0).round().max(1.0) as i32;
    for (n, glyph) in row.iter().enumerate() {
        let (x, (ink, _)) = (at(n), inks(glyph));
        if glyph.underline {
            let line = y + (cell.base + cell.size as i32 / 4).min(cell.height - thick);
            canvas.block(x, line, cell.width, thick, ink);
        }
        match glyph.c {
            ' ' => {}
            c if private(c) => {
                let next = row.get(n + 1).is_none_or(|next| next.c == ' ');
                let (wide, air) = if next && !fills(c) {
                    (cell.width * 2 - 2, 1)
                } else {
                    (cell.width, 0)
                };
                if let Some(mask) = fonts.picture(c, cell.size, wide, cell.height) {
                    canvas.stamp(&mask, x + air + mask.left, y + mask.top, ink);
                }
            }
            c => {
                if let Some(mask) = fonts.letter(glyph.bold, c, &cell) {
                    canvas.mask(&mask, (x, y + cell.base), ink);
                }
            }
        }
    }
}

/// A drawing of the font, and not a letter.
pub fn private(c: char) -> bool {
    matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{ffffd}')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_are_read_with_their_colors() {
        let row = read("a\x1b[0;1;38;2;1;2;3;48;5;8mb\x1b[4mc\x1b[0md\x1b[91me\x1b[7mf");
        assert_eq!(row.iter().map(|g| g.c).collect::<String>(), "abcdef");
        assert_eq!(row[0], Glyph { c: 'a', ..BLANK });
        let rgb = Color::Rgb(Rgb { r: 1, g: 2, b: 3 });
        assert_eq!(
            (row[1].fg, row[1].bg, row[1].bold),
            (rgb, Color::Index(8), true)
        );
        assert!(row[2].underline && row[2].bold);
        assert_eq!(row[3], Glyph { c: 'd', ..BLANK });
        assert_eq!(row[4].fg, Color::Index(9));
        assert!(row[5].standout);
        // Whatever comes, no harm.
        assert!(read("\x1b").is_empty() && read("\x1b[38;5").is_empty());
    }
}
