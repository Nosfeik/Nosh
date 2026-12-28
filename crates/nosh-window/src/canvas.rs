//! Drawing in logical pixels over a buffer of real ones. Every edge lands on
//! a whole pixel, at any scale.

use crate::fonts::{Fonts, Mask, Voice};
use crate::icons::{self, Icon};
use nosh_config::Rgb;
use tiny_skia::PixmapMut;

/// In logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn holds(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Smaller by `by` on each side, or bigger if it is negative.
    pub fn inset(&self, by: f32) -> Self {
        Self::new(
            self.x + by,
            self.y + by,
            self.w - 2.0 * by,
            self.h - 2.0 * by,
        )
    }

    pub fn moved(&self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    pub fn meets(&self, other: &Self) -> bool {
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    Left,
    Middle,
}

pub struct Canvas<'a> {
    pub map: PixmapMut<'a>,
    pub scale: f32,
    /// Where the window starts in the buffer, in real pixels: around it goes
    /// its shadow.
    pub origin: (i32, i32),
    /// How much of what is drawn is seen: 1, all.
    pub alpha: f32,
    /// Nothing is drawn out of here: left, top, right and bottom, in real
    /// pixels of the buffer.
    clip: (i32, i32, i32, i32),
}

/// A color between two.
pub fn mix(from: Rgb, to: Rgb, at: f32) -> Rgb {
    let one = |a: u8, b: u8| {
        let (a, b) = (f32::from(a), f32::from(b));
        (a + (b - a) * at.clamp(0.0, 1.0)).round() as u8
    };
    Rgb {
        r: one(from.r, to.r),
        g: one(from.g, to.g),
        b: one(from.b, to.b),
    }
}

/// The buffers of a window have blue first.
fn ink(color: Rgb) -> [u32; 4] {
    [color.b, color.g, color.r, 255].map(u32::from)
}

/// `cover` of 256.
fn blend(pixel: &mut [u8], ink: [u32; 4], cover: u32) {
    for (old, new) in pixel.iter_mut().zip(ink) {
        *old = ((new * cover + u32::from(*old) * (256 - cover) + 128) >> 8) as u8;
    }
}

impl<'a> Canvas<'a> {
    pub fn new(map: PixmapMut<'a>, scale: f32, origin: (i32, i32)) -> Self {
        let clip = (0, 0, map.width() as i32, map.height() as i32);
        Self {
            map,
            scale,
            origin,
            alpha: 1.0,
            clip,
        }
    }

    pub fn px(&self, value: f32) -> i32 {
        (value * self.scale).round() as i32
    }

    /// A rectangle in real pixels: corner and size.
    pub fn snap(&self, rect: &Rect) -> (i32, i32, i32, i32) {
        let (x, y) = (self.px(rect.x), self.px(rect.y));
        let (right, bottom) = (self.px(rect.right()), self.px(rect.bottom()));
        (x + self.origin.0, y + self.origin.1, right - x, bottom - y)
    }

    /// Draws with nothing out of a rectangle, nor out of the one there was.
    pub fn within<T>(&mut self, rect: &Rect, draw: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.clip;
        let (x, y, w, h) = self.snap(rect);
        self.clip = (
            x.max(before.0),
            y.max(before.1),
            (x + w).min(before.2),
            (y + h).min(before.3),
        );
        let out = draw(self);
        self.clip = before;
        out
    }

    /// Draws with less of it seen.
    pub fn faded<T>(&mut self, alpha: f32, draw: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.alpha;
        self.alpha *= alpha.clamp(0.0, 1.0);
        let out = draw(self);
        self.alpha = before;
        out
    }

    fn cover(&self) -> u32 {
        (self.alpha * 256.0).round() as u32
    }

    /// A stretch of a row in one color.
    fn run(&mut self, y: i32, from: i32, to: i32, color: [u32; 4], cover: u32) {
        let (left, top, right, bottom) = self.clip;
        let (from, to) = (from.max(left), to.min(right));
        if y < top || y >= bottom || from >= to || cover == 0 {
            return;
        }
        let row = y as usize * self.map.width() as usize;
        let pixels = &mut self.map.data_mut()[(row + from as usize) * 4..(row + to as usize) * 4];
        if cover >= 256 {
            let whole = color.map(|c| c as u8);
            for pixel in pixels.as_chunks_mut::<4>().0 {
                *pixel = whole;
            }
        } else {
            for pixel in pixels.as_chunks_mut::<4>().0 {
                blend(pixel, color, cover);
            }
        }
    }

    fn dot(&mut self, x: i32, y: i32, color: [u32; 4], cover: u32) {
        let (left, top, right, bottom) = self.clip;
        if x < left || x >= right || y < top || y >= bottom || cover == 0 {
            return;
        }
        let at = (y as usize * self.map.width() as usize + x as usize) * 4;
        blend(&mut self.map.data_mut()[at..at + 4], color, cover);
    }

    /// A rectangle with round corners; with `line`, only so many pixels of its
    /// edge.
    fn shape(&mut self, (x, y, w, h): (i32, i32, i32, i32), r: f32, line: Option<f32>, color: Rgb) {
        if w <= 0 || h <= 0 {
            return;
        }
        let (color, all) = (ink(color), self.cover());
        let r = r.min(w as f32 / 2.0).min(h as f32 / 2.0).max(0.0);
        let thick = line.map_or(0, |line| line.ceil() as i32);
        // The corners are the only ones worth measuring.
        let side = (r.ceil() as i32).max(thick).min((w + 1) / 2);
        let tall = (r.ceil() as i32).max(thick).min((h + 1) / 2);
        let inside = |radius: f32, dx: f32, dy: f32| {
            let (dx, dy) = ((r - dx).max(0.0), (r - dy).max(0.0));
            (radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0)
        };
        let cover = |dx: i32, dy: i32| {
            let (dx, dy) = (dx as f32 + 0.5, dy as f32 + 0.5);
            let outer = inside(r, dx, dy);
            let Some(line) = line else { return outer };
            // What is left of it without what is farther in than the line.
            let hollow = if r > line {
                inside(r - line, dx, dy)
            } else {
                1.0
            };
            let hole = hollow
                .min((dx - line + 0.5).clamp(0.0, 1.0))
                .min((dy - line + 0.5).clamp(0.0, 1.0));
            outer - hole.min(outer)
        };
        let (_, top, _, bottom) = self.clip;
        for row in (top - y).max(0)..(bottom - y).min(h) {
            let down = row.min(h - 1 - row);
            if down < tall {
                for column in 0..side {
                    let part = (cover(column, down) * all as f32).round() as u32;
                    self.dot(x + column, y + row, color, part);
                    let other = w - 1 - column;
                    if other > column {
                        self.dot(x + other, y + row, color, part);
                    }
                }
            } else if line.is_some() {
                self.run(y + row, x, x + thick, color, all);
                self.run(y + row, x + w - thick, x + w, color, all);
            } else {
                self.run(y + row, x, x + side, color, all);
                self.run(y + row, x + w - side, x + w, color, all);
            }
            if line.is_none() || down < thick {
                self.run(y + row, x + side, x + w - side, color, all);
            }
        }
    }

    pub fn round(&mut self, rect: &Rect, radius: f32, color: Rgb) {
        let place = self.snap(rect);
        self.shape(place, radius * self.scale, None, color);
    }

    /// The line around a rectangle, inside it.
    pub fn frame(&mut self, rect: &Rect, radius: f32, width: f32, color: Rgb) {
        let place = self.snap(rect);
        let thick = (width * self.scale).round().max(1.0);
        self.shape(place, radius * self.scale, Some(thick), color);
    }

    pub fn circle(&mut self, (cx, cy): (f32, f32), radius: f32, color: Rgb) {
        let rect = Rect::new(cx - radius, cy - radius, 2.0 * radius, 2.0 * radius);
        self.round(&rect, radius, color);
    }

    /// Fills with a flat color.
    pub fn fill(&mut self, rect: &Rect, color: Rgb) {
        let (x, y, w, h) = self.snap(rect);
        self.block(x, y, w, h, color);
    }

    pub fn block(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgb) {
        let (color, all) = (ink(color), self.cover());
        let (_, top, _, bottom) = self.clip;
        for row in y.max(top)..(y + h).min(bottom) {
            self.run(row, x, x + w, color, all);
        }
    }

    /// Something soft under what is loose over the window, as dark as said
    /// where it starts.
    pub fn shade(&mut self, rect: &Rect, radius: f32, dark: f32) {
        const FAR: f32 = 26.0;
        let (x, y, w, h) = self.snap(&rect.moved(0.0, 6.0));
        // What is under it is not seen, and it is most of it.
        let hole = self.snap(&rect.inset(radius * 0.4));
        let (r, far) = (radius * self.scale, FAR * self.scale);
        let half = (w as f32 / 2.0, h as f32 / 2.0);
        let out = far.ceil() as i32;
        let black = ink(Rgb::from(0x00_0000));
        let dark = dark * self.alpha * 256.0;
        let cover = |away: f32| {
            let left = 1.0 - (away / far).clamp(0.0, 1.0);
            (dark * left * left).round() as u32
        };
        // Between two corners it only depends on the row.
        let corner = r.ceil() as i32;
        let straight = (x + corner, x + w - corner);
        for row in y - out..y + h + out {
            let dy = (row as f32 + 0.5 - y as f32 - half.1).abs() - (half.1 - r);
            let under = (hole.1..hole.1 + hole.3).contains(&row);
            if !under && straight.0 < straight.1 {
                self.run(row, straight.0, straight.1, black, cover(dy - r));
            }
            let sides = if under {
                (hole.0, hole.0 + hole.2)
            } else {
                straight
            };
            for column in (x - out..sides.0).chain(sides.1.max(sides.0)..x + w + out) {
                let dx = (column as f32 + 0.5 - x as f32 - half.0).abs() - (half.0 - r);
                let away = if dx > 0.0 && dy > 0.0 {
                    dx.hypot(dy)
                } else {
                    dx.max(dy)
                };
                self.dot(column, row, black, cover(away - r));
            }
        }
    }

    pub fn icon(&mut self, icon: Icon, (cx, cy): (f32, f32), size: f32, color: Rgb) {
        let side = (size * self.scale).round().max(1.0);
        let mask = icons::mask(icon, side as u32);
        let x = (cx * self.scale - side / 2.0).round() as i32 + self.origin.0;
        let y = (cy * self.scale - side / 2.0).round() as i32 + self.origin.1;
        self.stamp(&mask, x + mask.left, y + mask.top, color);
    }

    /// Text with the middle of its capitals at `y`.
    #[allow(clippy::too_many_arguments)]
    pub fn text(
        &mut self,
        fonts: &mut Fonts,
        text: &str,
        voice: Voice,
        size: f32,
        (x, y): (f32, f32),
        anchor: Anchor,
        color: Rgb,
    ) {
        let px = size * self.scale;
        let shaped = fonts.shape(voice, px, text);
        let start = match anchor {
            Anchor::Left => x * self.scale,
            Anchor::Middle => x * self.scale - shaped.1 / 2.0,
        };
        let base = (y * self.scale + fonts.middle(voice, px)).round() as i32;
        for (id, at) in &shaped.0 {
            let quarters = ((start + at) * 4.0).round() as i32;
            let (whole, shift) = (quarters.div_euclid(4), quarters.rem_euclid(4));
            if let Some(mask) = fonts.glyph(voice, *id, px, shift as u8) {
                let place = (whole + self.origin.0, base + self.origin.1);
                self.mask(&mask, place, color);
            }
        }
    }

    /// A glyph with its pen at a place in real pixels.
    pub fn mask(&mut self, mask: &Mask, (x, y): (i32, i32), color: Rgb) {
        self.stamp(mask, x + mask.left, y - mask.top, color);
    }

    /// A glyph with its corner at a place.
    pub fn stamp(&mut self, mask: &Mask, x: i32, y: i32, color: Rgb) {
        let (color, all) = (ink(color), self.cover());
        let (left, top, right, bottom) = self.clip;
        let wide = self.map.width() as usize;
        let from = (left - x).clamp(0, mask.width as i32) as usize;
        let to = (right - x).clamp(0, mask.width as i32) as usize;
        if from >= to {
            return;
        }
        let pixels = self.map.data_mut();
        for row in (top - y).max(0)..(bottom - y).min(mask.height as i32) {
            let covers = &mask.data[row as usize * mask.width as usize..][from..to];
            let start = (y + row) as usize * wide + (x + from as i32) as usize;
            let under = &mut pixels[start * 4..(start + to - from) * 4];
            for (pixel, cover) in under.as_chunks_mut::<4>().0.iter_mut().zip(covers) {
                if *cover > 0 {
                    // Of 255 to of 256.
                    let part = u32::from(*cover) + u32::from(*cover >> 7);
                    blend(pixel, color, (part * all) >> 8);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tiny_skia::Pixmap;

    fn drawn(draw: impl FnOnce(&mut Canvas<'_>)) -> Vec<[u8; 4]> {
        let mut map = Pixmap::new(40, 40).unwrap();
        let mut canvas = Canvas::new(map.as_mut(), 1.0, (0, 0));
        draw(&mut canvas);
        map.data().as_chunks::<4>().0.to_vec()
    }

    #[test]
    fn a_box_is_full_and_its_corners_are_not() {
        let white = Rgb::from(0xff_ffff);
        let rect = Rect::new(5.0, 5.0, 30.0, 30.0);
        let full = drawn(|c| c.round(&rect, 8.0, white));
        let at = |all: &[[u8; 4]], x: usize, y: usize| all[y * 40 + x][0];
        assert_eq!((at(&full, 20, 20), at(&full, 5, 20)), (255, 255));
        assert_eq!((at(&full, 5, 5), at(&full, 4, 20)), (0, 0));
        assert!(at(&full, 7, 7) > 0);
        let line = drawn(|c| c.frame(&rect, 8.0, 2.0, white));
        assert_eq!((at(&line, 20, 5), at(&line, 6, 20)), (255, 255));
        assert_eq!((at(&line, 20, 20), at(&line, 20, 7)), (0, 0));
        // Both sides alike.
        for y in 0..40 {
            for x in 0..40 {
                assert_eq!(at(&line, x, y), at(&line, 39 - x, y), "{x},{y}");
                assert_eq!(at(&line, x, y), at(&line, x, 39 - y), "{x},{y}");
            }
        }
    }

    #[test]
    fn nothing_is_drawn_out_of_where_it_may() {
        let red = Rgb::from(0xff_0000);
        let all = drawn(|c| {
            c.within(&Rect::new(10.0, 10.0, 10.0, 10.0), |c| {
                c.round(&Rect::new(-9.0, -9.0, 90.0, 90.0), 3.0, red);
                c.frame(&Rect::new(8.0, 8.0, 20.0, 20.0), 3.0, 2.0, red);
                c.icon(Icon::Ghost, (15.0, 15.0), 38.0, red);
            });
        });
        for (n, pixel) in all.iter().enumerate() {
            let (x, y) = (n % 40, n / 40);
            let inside = (10..20).contains(&x) && (10..20).contains(&y);
            assert_eq!(pixel[3] > 0, inside, "{x},{y}");
        }
    }

    #[test]
    fn half_of_a_color_is_half_of_it() {
        let white = Rgb::from(0xff_ffff);
        let all = drawn(|c| {
            c.faded(0.5, |c| c.fill(&Rect::new(0.0, 0.0, 40.0, 40.0), white));
        });
        assert!((126..=129).contains(&all[100][0]), "{:?}", all[100]);
        assert_eq!(mix(Rgb::from(0), white, 0.5).r, 128);
    }
}
