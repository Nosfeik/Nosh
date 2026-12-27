//! A terminal that is only looked at: rows with escape sequences in, a
//! picture out, as kitty draws them.

use crate::canvas::{Canvas, Rect};
use crate::fonts::{Cell, Fonts};
use crate::look::{Tones, indexed};
use nosh_config::{Color, Rgb};
use tiny_skia::{Pixmap, PixmapMut};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Glyph {
    c: char,
    fg: Color,
    bg: Color,
    bold: bool,
    underline: bool,
    standout: bool,
}

const BLANK: Glyph = Glyph {
    c: ' ',
    fg: Color::Default,
    bg: Color::Default,
    bold: false,
    underline: false,
    standout: false,
};

/// The characters of a row, with what the escape sequences before each one
/// say.
fn read(row: &str) -> Vec<Glyph> {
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

/// Cuts a row where the terminal would: at the column, whatever is there.
fn wrap(row: Vec<Glyph>, columns: usize) -> Vec<Vec<Glyph>> {
    if row.is_empty() {
        return vec![row];
    }
    row.chunks(columns.max(1)).map(<[Glyph]>::to_vec).collect()
}

/// How a terminal is laid out in a box of so many pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Grid {
    pub cell: Cell,
    pub columns: usize,
    pub rows: usize,
    left: i32,
    top: i32,
}

impl Grid {
    /// `air` is what is left around, in logical pixels.
    pub fn new(cell: Cell, (width, height): (i32, i32), air: f32, scale: f32) -> Self {
        let pad = (air * scale).round() as i32;
        let columns = ((width - 2 * pad) / cell.width).max(1);
        // The air between two rows does not count for the last one.
        let rows = ((height - 2 * pad + cell.height / 8) / cell.height).max(1);
        Self {
            cell,
            columns: columns as usize,
            rows: rows as usize,
            left: (width - columns * cell.width) / 2,
            top: pad,
        }
    }
}

/// Draws blocks of rows one under another, with an empty row between them if
/// there has to be. One that does not fit is not there: never half a prompt.
#[allow(clippy::too_many_arguments)]
pub fn picture(
    fonts: &mut Fonts,
    blocks: &[Vec<String>],
    grid: &Grid,
    (width, height): (i32, i32),
    radius: f32,
    apart: bool,
    tones: &Tones,
    text: Rgb,
) -> Option<Pixmap> {
    let mut rows: Vec<Vec<Glyph>> = Vec::new();
    for block in blocks {
        let mut more: Vec<Vec<Glyph>> = block
            .iter()
            .flat_map(|row| wrap(read(row), grid.columns))
            .collect();
        // The first one is there as far as it goes, if it is long.
        if rows.is_empty() {
            more.truncate(grid.rows);
        }
        if rows.len() + more.len() > grid.rows {
            continue;
        }
        rows.extend(more);
        if apart {
            rows.push(Vec::new());
        }
    }
    let mut map = Pixmap::new(width as u32, height as u32)?;
    let mut canvas = Canvas {
        map: PixmapMut::from_bytes(map.data_mut(), width as u32, height as u32)?,
        scale: 1.0,
        origin: (0, 0),
    };
    let whole = Rect::new(0.0, 0.0, width as f32, height as f32);
    canvas.round(&whole, radius, tones.terminal);
    for (n, row) in rows.iter().enumerate() {
        let y = grid.top + n as i32 * grid.cell.height;
        draw_row(&mut canvas, fonts, row, grid, y, tones, text);
    }
    Some(map)
}

fn draw_row(
    canvas: &mut Canvas<'_>,
    fonts: &mut Fonts,
    row: &[Glyph],
    grid: &Grid,
    y: i32,
    tones: &Tones,
    text: Rgb,
) {
    let cell = grid.cell;
    let at = |n: usize| grid.left + n as i32 * cell.width;
    let color = |color: Color, own: Rgb| match color {
        Color::Default => own,
        Color::Index(index) => indexed(index, tones),
        Color::Rgb(rgb) => rgb,
    };
    let inks = |glyph: &Glyph| {
        let (fg, bg) = (color(glyph.fg, text), color(glyph.bg, tones.terminal));
        if glyph.standout { (bg, fg) } else { (fg, bg) }
    };
    // Every background first: a drawing is wider than its cell.
    for (n, glyph) in row.iter().enumerate() {
        let (_, bg) = inks(glyph);
        if bg != tones.terminal {
            canvas.block(at(n), y, cell.width, cell.height, bg);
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
            // The two ends of a band, which terminals draw themselves.
            '\u{e0b6}' | '\u{e0b4}' => {
                half_round(canvas, (x, y), &cell, glyph.c == '\u{e0b6}', ink);
            }
            c if private(c) => {
                let next = row.get(n + 1).is_none_or(|next| next.c == ' ');
                let (wide, air) = if next {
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

fn private(c: char) -> bool {
    matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{ffffd}')
}

/// Half an ellipse as tall as the cell, against one of its sides.
fn half_round(canvas: &mut Canvas<'_>, (x, y): (i32, i32), cell: &Cell, left: bool, ink: Rgb) {
    let (wide, tall) = (cell.width, cell.height);
    let data = (0..tall)
        .flat_map(|row| (0..wide).map(move |column| (row, column)))
        .map(|(row, column)| {
            // Sixteen looks at each pixel.
            let inside = (0..16)
                .filter(|n| {
                    let dx = (column as f32 + ((n % 4) as f32 + 0.5) / 4.0) / wide as f32;
                    let dy = (row as f32 + ((n / 4) as f32 + 0.5) / 4.0) / tall as f32;
                    let dx = if left { 1.0 - dx } else { dx };
                    let dy = dy * 2.0 - 1.0;
                    dx * dx + dy * dy <= 1.0
                })
                .count();
            (inside * 255 / 16) as u8
        })
        .collect();
    let mask = crate::fonts::Mask {
        left: 0,
        top: 0,
        width: wide as u32,
        height: tall as u32,
        data,
    };
    canvas.stamp(&mask, x, y, ink);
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

    #[test]
    fn a_long_row_is_cut_at_the_column() {
        let cut = wrap(read(&"x".repeat(130)), 64);
        assert_eq!(cut.iter().map(Vec::len).collect::<Vec<_>>(), [64, 64, 2]);
        assert_eq!(wrap(Vec::new(), 64).len(), 1);
    }
}
