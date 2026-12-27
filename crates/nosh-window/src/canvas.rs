//! Drawing in logical pixels over a buffer of real ones. Every edge lands on
//! a whole pixel, at any scale.

use crate::fonts::{Fonts, Mask, Voice};
use crate::icons::Icon;
use nosh_config::Rgb;
use tiny_skia::{
    FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, PixmapMut, Stroke, Transform,
};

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
}

/// The buffers of a window have blue first; everything drawn here is a flat
/// color, so it is enough to say each one the other way around.
fn paint(color: Rgb) -> Paint<'static> {
    let mut paint = Paint::default();
    paint.set_color_rgba8(color.b, color.g, color.r, 255);
    paint.anti_alias = true;
    paint
}

/// A rectangle with round corners, in real pixels.
fn rounded(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Option<Path> {
    let r = radius.min(w / 2.0).min(h / 2.0).max(0.0);
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let mut path = PathBuilder::new();
    push_rounded(&mut path, x, y, w, h, r);
    path.finish()
}

fn push_rounded(path: &mut PathBuilder, x: f32, y: f32, w: f32, h: f32, r: f32) {
    // How far the handles of a quarter of a circle go.
    let k = r * 0.447_715_3;
    let (right, bottom) = (x + w, y + h);
    path.move_to(x + r, y);
    path.line_to(right - r, y);
    path.cubic_to(right - k, y, right, y + k, right, y + r);
    path.line_to(right, bottom - r);
    path.cubic_to(right, bottom - k, right - k, bottom, right - r, bottom);
    path.line_to(x + r, bottom);
    path.cubic_to(x + k, bottom, x, bottom - k, x, bottom - r);
    path.line_to(x, y + r);
    path.cubic_to(x, y + k, x + k, y, x + r, y);
    path.close();
}

impl Canvas<'_> {
    pub fn px(&self, value: f32) -> i32 {
        (value * self.scale).round() as i32
    }

    /// A rectangle in real pixels: corner and size.
    pub fn snap(&self, rect: &Rect) -> (i32, i32, i32, i32) {
        let (x, y) = (self.px(rect.x), self.px(rect.y));
        let (right, bottom) = (self.px(rect.right()), self.px(rect.bottom()));
        (x + self.origin.0, y + self.origin.1, right - x, bottom - y)
    }

    pub fn round(&mut self, rect: &Rect, radius: f32, color: Rgb) {
        let (x, y, w, h) = self.snap(rect);
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        if let Some(path) = rounded(x, y, w, h, radius * self.scale) {
            let paint = paint(color);
            self.map.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }
    }

    /// The line around a rectangle, inside it.
    pub fn frame(&mut self, rect: &Rect, radius: f32, width: f32, color: Rgb) {
        let (x, y, w, h) = self.snap(rect);
        let (x, y, w, h) = (x as f32, y as f32, w as f32, h as f32);
        let thick = (width * self.scale).max(1.0);
        let r = (radius * self.scale).min(w / 2.0).min(h / 2.0);
        let mut path = PathBuilder::new();
        push_rounded(&mut path, x, y, w, h, r);
        push_rounded(
            &mut path,
            x + thick,
            y + thick,
            w - 2.0 * thick,
            h - 2.0 * thick,
            (r - thick).max(0.0),
        );
        if let Some(path) = path.finish() {
            let paint = paint(color);
            self.map.fill_path(
                &path,
                &paint,
                FillRule::EvenOdd,
                Transform::identity(),
                None,
            );
        }
    }

    pub fn circle(&mut self, (cx, cy): (f32, f32), radius: f32, color: Rgb) {
        let rect = Rect::new(cx - radius, cy - radius, 2.0 * radius, 2.0 * radius);
        self.round(&rect, radius, color);
    }

    /// Fills with a flat color, without soft edges.
    pub fn fill(&mut self, rect: &Rect, color: Rgb) {
        let (x, y, w, h) = self.snap(rect);
        self.block(x, y, w, h, color);
    }

    pub fn block(&mut self, x: i32, y: i32, w: i32, h: i32, color: Rgb) {
        let rect = tiny_skia::Rect::from_xywh(x as f32, y as f32, w as f32, h as f32);
        if let Some(rect) = rect {
            let mut paint = paint(color);
            paint.anti_alias = false;
            self.map
                .fill_rect(rect, &paint, Transform::identity(), None);
        }
    }

    pub fn icon(&mut self, icon: Icon, (cx, cy): (f32, f32), size: f32, color: Rgb, behind: Rgb) {
        let zoom = size * self.scale / 24.0;
        let (x, y) = (
            (cx * self.scale - 12.0 * zoom).round() + self.origin.0 as f32,
            (cy * self.scale - 12.0 * zoom).round() + self.origin.1 as f32,
        );
        let place = Transform::from_row(zoom, 0.0, 0.0, zoom, x, y);
        for part in icon.parts() {
            let ink = paint(if part.cut { behind } else { color });
            if part.width > 0.0 {
                let stroke = Stroke {
                    width: part.width,
                    line_cap: LineCap::Round,
                    line_join: LineJoin::Round,
                    ..Stroke::default()
                };
                self.map.stroke_path(&part.path, &ink, &stroke, place, None);
            } else {
                self.map
                    .fill_path(&part.path, &ink, FillRule::Winding, place, None);
            }
        }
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
        let (glyphs, wide) = fonts.shape(voice, px, text);
        let start = match anchor {
            Anchor::Left => x * self.scale,
            Anchor::Middle => x * self.scale - wide / 2.0,
        };
        let base = (y * self.scale + fonts.middle(voice, px)).round() as i32;
        for (id, at) in glyphs {
            let quarters = ((start + at) * 4.0).round() as i32;
            let (whole, shift) = (quarters.div_euclid(4), quarters.rem_euclid(4));
            if let Some(mask) = fonts.glyph(voice, id, px, shift as u8) {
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
        let (wide, tall) = (self.map.width() as i32, self.map.height() as i32);
        let ink = [color.b, color.g, color.r, 255].map(u32::from);
        let pixels = self.map.data_mut();
        for row in 0..mask.height as i32 {
            let to = y + row;
            if to < 0 || to >= tall {
                continue;
            }
            for column in 0..mask.width as i32 {
                let at = x + column;
                if at < 0 || at >= wide {
                    continue;
                }
                let cover =
                    u32::from(mask.data[(row as u32 * mask.width) as usize + column as usize]);
                if cover == 0 {
                    continue;
                }
                let place = ((to * wide + at) * 4) as usize;
                for (old, new) in pixels[place..place + 4].iter_mut().zip(ink) {
                    let mixed = new * cover + u32::from(*old) * (255 - cover);
                    *old = ((mixed + 127) / 255) as u8;
                }
            }
        }
    }

    /// Another picture, over this one, with its corner at a place in real
    /// pixels. Nearly all of it hides what is under it, and that is copied.
    pub fn picture(&mut self, picture: &tiny_skia::Pixmap, x: i32, y: i32) {
        let (wide, tall) = (self.map.width() as i32, self.map.height() as i32);
        let from = (-x).max(0) as usize;
        let to = (wide - x).clamp(0, picture.width() as i32) as usize;
        if from >= to {
            return;
        }
        let long = picture.width() as usize * 4;
        let pixels = self.map.data_mut();
        for (n, row) in picture.data().chunks_exact(long).enumerate() {
            let down = y + n as i32;
            if down < 0 || down >= tall {
                continue;
            }
            let row = &row[from * 4..to * 4];
            let start = ((down * wide + x) * 4) as usize + from * 4;
            let under = &mut pixels[start..start + row.len()];
            // Only the corners let something through.
            if row[3] == 255 {
                under.copy_from_slice(row);
                continue;
            }
            let pairs = under.as_chunks_mut::<4>().0.iter_mut();
            for (old, new) in pairs.zip(row.as_chunks::<4>().0) {
                let rest = 255 - u32::from(new[3]);
                for (old, new) in old.iter_mut().zip(new) {
                    *old = *new + ((u32::from(*old) * rest + 127) / 255) as u8;
                }
            }
        }
    }
}
