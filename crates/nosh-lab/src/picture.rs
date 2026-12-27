//! Draws the screen of a shell, without opening any window.

use ab_glyph::{Font, FontVec, PxScale, ScaleFont};
use std::io::{self, BufWriter};
use std::path::Path;

/// The terminal's own colors: the background, the letters, the cursor, and
/// the first sixteen.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub background: u32,
    pub text: u32,
    pub cursor: u32,
    pub palette: [u32; 16],
}

impl Look {
    /// A kitty, dark and light, with the cursor in the accent.
    pub const DARK: Self = Self {
        background: 0x16181d,
        text: 0xdce2ec,
        cursor: 0xf75e7d,
        palette: [
            0x1c1f26, 0x7896cc, 0x3b82f6, 0xa3c4f3, 0x4a8ff5, 0x6ea8f7, 0x38bdf8, 0xdce2ec,
            0x5f6f94, 0xbfdbfe, 0x60a5fa, 0xc7dcfc, 0x93c5fd, 0xa5d8fd, 0x7dd3fc, 0xdbeafe,
        ],
    };
    pub const LIGHT: Self = Self {
        background: 0xfafafb,
        text: 0x222226,
        cursor: 0xd11f42,
        palette: [
            0x241f31, 0xc01c28, 0x26a269, 0x9c6e00, 0x1c71d8, 0x813d9c, 0x0e7c86, 0x77767b,
            0x5e5c64, 0xe01b24, 0x2ec27e, 0xc88800, 0x3584e4, 0x9141ac, 0x12939e, 0x3d3846,
        ],
    };
}

/// Some rows of a screen, to be drawn with a look.
pub struct Scene<'a> {
    pub screen: &'a vt100::Screen,
    pub look: Look,
}

pub struct Picture {
    regular: FontVec,
    bold: FontVec,
    scale: PxScale,
    cell: (u32, u32),
    ascent: f32,
}

const PAD: u32 = 36;
const FONTS: &[(&str, &str)] = &[
    (
        "/usr/share/fonts/TTF/JetBrainsMonoNerdFont-Regular.ttf",
        "/usr/share/fonts/TTF/JetBrainsMonoNerdFont-Bold.ttf",
    ),
    (
        "/usr/share/fonts/TTF/MononokiNerdFont-Regular.ttf",
        "/usr/share/fonts/TTF/MononokiNerdFont-Bold.ttf",
    ),
    (
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSansMono-Bold.ttf",
    ),
];

impl Picture {
    /// `size`: the height of the letters in pixels.
    pub fn new(size: f32) -> io::Result<Self> {
        let load = |path: &str| {
            let bytes = std::fs::read(path)?;
            FontVec::try_from_vec(bytes).map_err(io::Error::other)
        };
        let (regular, bold) = FONTS
            .iter()
            .find_map(|(r, b)| Some((load(r).ok()?, load(b).ok()?)))
            .ok_or_else(|| io::Error::other("no font to draw with"))?;
        let scale = regular
            .pt_to_px_scale(size * 0.75)
            .unwrap_or(PxScale::from(size));
        let font = regular.as_scaled(scale);
        let width = font.h_advance(font.glyph_id('0')).round() as u32;
        let height = (font.height() + font.line_gap()) * 1.1;
        let ascent = font.ascent() + (height - font.height()) / 2.0;
        Ok(Self {
            scale,
            cell: (width, height.round() as u32),
            ascent,
            regular,
            bold,
        })
    }

    /// Draws the scenes one under another, each with its own background and
    /// only the rows that have something.
    pub fn save(&self, scenes: &[Scene<'_>], path: &Path) -> io::Result<()> {
        let used: Vec<u16> = scenes.iter().map(|s| rows_used(s.screen)).collect();
        let columns = scenes.iter().map(|s| s.screen.size().1).max().unwrap_or(80);
        let width = u32::from(columns) * self.cell.0 + PAD * 2;
        let heights: Vec<u32> = used
            .iter()
            .map(|r| u32::from(*r) * self.cell.1 + PAD * 2)
            .collect();
        let height = heights.iter().sum();
        let mut canvas = Canvas {
            width,
            pixels: vec![0; (width * height * 3) as usize],
        };
        let mut top = 0;
        for ((scene, rows), tall) in scenes.iter().zip(&used).zip(&heights) {
            canvas.fill(0, top, width, *tall, scene.look.background);
            self.screen(&mut canvas, scene, *rows, (0, top + PAD));
            top += tall;
        }
        write(&canvas, height, path)
    }

    /// Draws the scenes side by side, all their rows.
    pub fn beside(&self, scenes: &[Scene<'_>], path: &Path) -> io::Result<()> {
        let wide = |s: &Scene<'_>| u32::from(s.screen.size().1) * self.cell.0 + PAD * 2;
        let rows = scenes.iter().map(|s| s.screen.size().0).max().unwrap_or(1);
        let height = u32::from(rows) * self.cell.1 + PAD * 2;
        let mut canvas = Canvas {
            width: scenes.iter().map(wide).sum(),
            pixels: Vec::new(),
        };
        canvas.pixels = vec![0; (canvas.width * height * 3) as usize];
        let mut left = 0;
        for scene in scenes {
            canvas.fill(left, 0, wide(scene), height, scene.look.background);
            self.screen(&mut canvas, scene, scene.screen.size().0, (left, PAD));
            left += wide(scene);
        }
        write(&canvas, height, path)
    }

    fn screen(&self, canvas: &mut Canvas, scene: &Scene<'_>, rows: u16, at: (u32, u32)) {
        let (wide, tall) = self.cell;
        let look = &scene.look;
        // The drawings of the font are wider than their cell: first all the
        // backgrounds, then the letters.
        let cells = (0..rows).flat_map(|r| (0..scene.screen.size().1).map(move |c| (r, c)));
        for letters in [false, true] {
            for (row, column) in cells.clone() {
                let Some(cell) = scene.screen.cell(row, column) else {
                    continue;
                };
                let (x, y) = (
                    at.0 + PAD + u32::from(column) * wide,
                    at.1 + u32::from(row) * tall,
                );
                let mut fg = color(cell.fgcolor(), look, look.text);
                let mut bg = color(cell.bgcolor(), look, look.background);
                if cell.inverse() {
                    std::mem::swap(&mut fg, &mut bg);
                }
                let span = if cell.is_wide() { wide * 2 } else { wide };
                if !letters {
                    if bg != look.background {
                        canvas.fill(x, y, span, tall, bg);
                    }
                    continue;
                }
                if cell.underline() {
                    let at = y + self.ascent as u32 + tall / 9;
                    canvas.fill(x, at, span, (tall / 18).max(2), fg);
                }
                for c in cell.contents().chars() {
                    self.glyph(canvas, c, cell.bold(), x, y, fg);
                }
            }
        }
        let (row, column) = scene.screen.cursor_position();
        if !scene.screen.hide_cursor() && row < rows {
            let (x, y) = (
                at.0 + PAD + u32::from(column) * wide,
                at.1 + u32::from(row) * tall,
            );
            canvas.fill(x, y + 2, 4, tall - 4, look.cursor);
        }
    }

    fn glyph(&self, canvas: &mut Canvas, c: char, bold: bool, x: u32, y: u32, color: u32) {
        let font = if bold { &self.bold } else { &self.regular };
        let place = ab_glyph::point(x as f32, y as f32 + self.ascent);
        let glyph = font.glyph_id(c).with_scale_and_position(self.scale, place);
        if let Some(outline) = font.outline_glyph(glyph) {
            let bounds = outline.px_bounds();
            outline.draw(|dx, dy, cover| {
                let (px, py) = (
                    bounds.min.x as i64 + i64::from(dx),
                    bounds.min.y as i64 + i64::from(dy),
                );
                canvas.blend(px, py, color, cover);
            });
        }
    }
}

fn write(canvas: &Canvas, height: u32, path: &Path) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let file = BufWriter::new(std::fs::File::create(path)?);
    let mut encoder = png::Encoder::new(file, canvas.width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder
        .write_header()
        .and_then(|mut w| w.write_image_data(&canvas.pixels))
        .map_err(io::Error::other)
}

fn rows_used(screen: &vt100::Screen) -> u16 {
    let (rows, columns) = screen.size();
    let last = (0..rows)
        .rev()
        .find(|r| {
            (0..columns).any(|c| {
                screen
                    .cell(*r, c)
                    .is_some_and(|cell| cell.has_contents() && cell.contents() != " ")
            })
        })
        .map_or(1, |r| r + 1);
    last.max(screen.cursor_position().0 + 1)
}

fn color(color: vt100::Color, look: &Look, default: u32) -> u32 {
    match color {
        vt100::Color::Default => default,
        vt100::Color::Rgb(r, g, b) => u32::from_be_bytes([0, r, g, b]),
        vt100::Color::Idx(i @ 0..=15) => look.palette[usize::from(i)],
        vt100::Color::Idx(i @ 16..=231) => {
            let step = |v: u8| if v == 0 { 0 } else { 55 + v * 40 };
            let i = i - 16;
            u32::from_be_bytes([0, step(i / 36), step(i / 6 % 6), step(i % 6)])
        }
        vt100::Color::Idx(i) => {
            let v = 8 + (i - 232) * 10;
            u32::from_be_bytes([0, v, v, v])
        }
    }
}

struct Canvas {
    width: u32,
    pixels: Vec<u8>,
}

impl Canvas {
    fn fill(&mut self, x: u32, y: u32, width: u32, height: u32, color: u32) {
        for row in y..y + height {
            for column in x..x + width {
                self.blend(i64::from(column), i64::from(row), color, 1.0);
            }
        }
    }

    fn blend(&mut self, x: i64, y: i64, color: u32, cover: f32) {
        if x < 0 || y < 0 || x >= i64::from(self.width) {
            return;
        }
        let at = ((y as usize) * self.width as usize + x as usize) * 3;
        let [_, r, g, b] = color.to_be_bytes();
        if let Some(pixel) = self.pixels.get_mut(at..at + 3) {
            for (old, new) in pixel.iter_mut().zip([r, g, b]) {
                *old = (f32::from(*old) + (f32::from(new) - f32::from(*old)) * cover.min(1.0))
                    .round() as u8;
            }
        }
    }
}
