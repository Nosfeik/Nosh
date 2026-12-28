//! The drawings of the window, made here on a grid of 24. The ghost is
//! nosbar's own (`docs/img/fantasma.svg` in its repository).

use crate::fonts::Mask;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use tiny_skia::{
    BlendMode, FillRule, LineCap, LineJoin, Paint, Path, PathBuilder, Pixmap, Stroke, Transform,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Icon {
    Ghost,
    Reset,
    Close,
    Back,
    Forward,
    Eye,
    Hidden,
    Result,
    Machine,
    Folder,
    Git,
    Vpn,
    Target,
    Screen,
    Moon,
    Sun,
    Picture,
    Undo,
    Shape,
    Pieces,
    Palette,
    Past,
    Line,
    Tools,
    Search,
    Plus,
    Up,
    Down,
    Grip,
    Sliders,
    /// A piece that has no drawing.
    Piece,
    /// None of them.
    Nothing,
    /// The prompt in one line, and with another over or under it.
    One,
    Above,
    Below,
    Minus,
    Trash,
    Check,
    Pencil,
    /// Went well, or not.
    Ended,
}

thread_local! {
    static MADE: RefCell<HashMap<(Icon, u32), Rc<Mask>>> = RefCell::default();
}

/// A drawing in so many pixels, made once.
pub fn mask(icon: Icon, side: u32) -> Rc<Mask> {
    MADE.with_borrow_mut(|made| {
        let new = || Rc::new(draw(icon, side));
        made.entry((icon, side)).or_insert_with(new).clone()
    })
}

fn draw(icon: Icon, side: u32) -> Mask {
    // Half a line may go out of its box.
    let air = side.div_ceil(16);
    let whole = side + 2 * air;
    let zoom = side as f32 / 24.0;
    let place = Transform::from_row(zoom, 0.0, 0.0, zoom, air as f32, air as f32);
    let Some(mut map) = Pixmap::new(whole, whole) else {
        return Mask {
            left: 0,
            top: 0,
            width: 0,
            height: 0,
            data: Vec::new(),
        };
    };
    for part in icon.parts() {
        let mut ink = Paint::default();
        ink.set_color_rgba8(255, 255, 255, 255);
        ink.anti_alias = true;
        if part.cut {
            ink.blend_mode = BlendMode::DestinationOut;
        }
        if part.width > 0.0 {
            let stroke = Stroke {
                width: part.width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            map.stroke_path(&part.path, &ink, &stroke, place, None);
        } else {
            map.fill_path(&part.path, &ink, FillRule::Winding, place, None);
        }
    }
    Mask {
        left: -(air as i32),
        top: -(air as i32),
        width: whole,
        height: whole,
        data: map.data().iter().skip(3).step_by(4).copied().collect(),
    }
}

pub struct Part {
    pub path: Path,
    /// Of the line; 0 fills it.
    pub width: f32,
    /// It takes away what is under it: a gap between two lines.
    pub cut: bool,
}

#[derive(Default)]
struct Pen {
    parts: Vec<Part>,
}

impl Pen {
    fn draw(&mut self, width: f32, cut: bool, path: impl FnOnce(&mut PathBuilder)) {
        let mut builder = PathBuilder::new();
        path(&mut builder);
        self.parts
            .extend(builder.finish().map(|path| Part { path, width, cut }));
    }

    fn line(&mut self, points: &[(f32, f32)]) {
        self.draw(LINE, false, |p| polyline(p, points));
    }

    fn closed(&mut self, points: &[(f32, f32)]) {
        self.draw(LINE, false, |p| {
            polyline(p, points);
            p.close();
        });
    }

    fn dot(&mut self, x: f32, y: f32, radius: f32) {
        self.draw(0.0, false, |p| p.push_circle(x, y, radius));
    }

    fn ring(&mut self, x: f32, y: f32, radius: f32) {
        self.draw(LINE, false, |p| p.push_circle(x, y, radius));
    }
}

const LINE: f32 = 2.3;

fn polyline(path: &mut PathBuilder, points: &[(f32, f32)]) {
    for (at, (x, y)) in points.iter().enumerate() {
        if at == 0 {
            path.move_to(*x, *y);
        } else {
            path.line_to(*x, *y);
        }
    }
}

/// An arc of a circle, from one angle to another, in degrees and clockwise.
fn arc(path: &mut PathBuilder, (cx, cy): (f32, f32), radius: f32, from: f32, to: f32) {
    let steps = ((to - from).abs() / 45.0).ceil().max(1.0);
    let step = ((to - from) / steps).to_radians();
    let handle = radius * 4.0 / 3.0 * (step / 4.0).tan();
    let mut angle = from.to_radians();
    path.move_to(cx + radius * angle.cos(), cy + radius * angle.sin());
    for _ in 0..steps as usize {
        let next = angle + step;
        let (x0, y0) = (cx + radius * angle.cos(), cy + radius * angle.sin());
        let (x1, y1) = (cx + radius * next.cos(), cy + radius * next.sin());
        path.cubic_to(
            x0 - handle * angle.sin(),
            y0 + handle * angle.cos(),
            x1 + handle * next.sin(),
            y1 - handle * next.cos(),
            x1,
            y1,
        );
        angle = next;
    }
}

fn lens(path: &mut PathBuilder) {
    path.move_to(1.8, 12.0);
    path.cubic_to(4.2, 7.6, 7.8, 5.2, 12.0, 5.2);
    path.cubic_to(16.2, 5.2, 19.8, 7.6, 22.2, 12.0);
    path.cubic_to(19.8, 16.4, 16.2, 18.8, 12.0, 18.8);
    path.cubic_to(7.8, 18.8, 4.2, 16.4, 1.8, 12.0);
    path.close();
}

impl Icon {
    pub fn parts(self) -> Vec<Part> {
        let mut pen = Pen::default();
        match self {
            Self::Ghost => {
                // Its own box is 224 wide and starts at 16, 12.
                let at = |x: f32, y: f32| ((x - 16.0) * 24.0 / 224.0, (y - 12.0) * 24.0 / 224.0);
                pen.draw(24.0 * 24.0 / 224.0, false, |p| {
                    let (x, y) = at(40.0, 120.0);
                    let (right, _) = at(216.0, 120.0);
                    let radius = (right - x) / 2.0;
                    let (_, low) = at(0.0, 216.0);
                    let (_, high) = at(0.0, 192.0);
                    arc(p, (x + radius, y), radius, 180.0, 360.0);
                    let step = (right - x) / 6.0;
                    p.line_to(right, low);
                    for n in 1..6u8 {
                        let y = if n % 2 == 1 { high } else { low };
                        p.line_to(right - step * f32::from(n), y);
                    }
                    p.line_to(x, low);
                    p.close();
                });
                for x in [104.0, 160.0] {
                    let (x, y) = at(x, 116.0);
                    pen.dot(x, y, 16.0 * 24.0 / 224.0);
                }
            }
            Self::Reset => {
                pen.draw(LINE, false, |p| arc(p, (12.8, 12.0), 8.0, 180.0, 490.0));
                pen.line(&[(1.6, 9.4), (4.8, 12.9), (8.2, 9.5)]);
            }
            Self::Close => {
                pen.line(&[(5.0, 5.0), (19.0, 19.0)]);
                pen.line(&[(19.0, 5.0), (5.0, 19.0)]);
            }
            Self::Back => pen.line(&[(15.0, 5.5), (8.5, 12.0), (15.0, 18.5)]),
            Self::Forward => pen.line(&[(9.0, 5.5), (15.5, 12.0), (9.0, 18.5)]),
            Self::Eye => {
                pen.draw(LINE, false, lens);
                pen.dot(12.0, 12.0, 3.2);
            }
            Self::Hidden => {
                pen.draw(LINE, false, lens);
                pen.dot(12.0, 12.0, 3.2);
                pen.draw(5.6, true, |p| polyline(p, &[(5.2, 3.4), (20.6, 18.8)]));
                pen.line(&[(3.8, 3.8), (20.2, 20.2)]);
            }
            Self::Result => {
                pen.ring(12.0, 13.6, 7.8);
                pen.line(&[(9.4, 2.2), (14.6, 2.2)]);
                pen.line(&[(12.0, 13.6), (12.0, 9.2)]);
                pen.line(&[(18.2, 6.2), (19.6, 4.8)]);
            }
            Self::Machine => {
                for y in [2.6, 9.4, 16.2] {
                    pen.draw(0.0, false, |p| {
                        polyline(p, &[(3.0, y), (21.0, y), (21.0, y + 5.4), (3.0, y + 5.4)]);
                        p.close();
                    });
                    pen.draw(0.0, true, |p| {
                        p.push_circle(6.4, y + 2.7, 1.1);
                        p.push_circle(9.8, y + 2.7, 1.1);
                    });
                }
            }
            Self::Folder => pen.closed(&[
                (2.8, 5.0),
                (9.4, 5.0),
                (11.6, 7.6),
                (21.2, 7.6),
                (21.2, 19.2),
                (2.8, 19.2),
            ]),
            Self::Git => {
                pen.ring(6.4, 5.2, 2.5);
                pen.ring(6.4, 18.8, 2.5);
                pen.ring(17.6, 7.4, 2.5);
                pen.line(&[(6.4, 7.7), (6.4, 16.3)]);
                pen.draw(LINE, false, |p| {
                    p.move_to(17.6, 9.9);
                    p.cubic_to(17.6, 14.4, 6.4, 11.4, 6.4, 16.3);
                });
            }
            Self::Vpn => {
                pen.draw(LINE, false, |p| {
                    p.move_to(12.0, 2.2);
                    p.line_to(20.0, 5.4);
                    p.line_to(20.0, 11.0);
                    p.cubic_to(20.0, 16.2, 16.8, 20.0, 12.0, 21.8);
                    p.cubic_to(7.2, 20.0, 4.0, 16.2, 4.0, 11.0);
                    p.line_to(4.0, 5.4);
                    p.close();
                });
                pen.dot(12.0, 10.2, 2.1);
                pen.line(&[(12.0, 11.0), (12.0, 15.2)]);
            }
            Self::Target => {
                pen.ring(12.0, 12.0, 7.4);
                for (from, to) in [(1.8, 7.4), (16.6, 22.2)] {
                    pen.line(&[(12.0, from), (12.0, to)]);
                    pen.line(&[(from, 12.0), (to, 12.0)]);
                }
            }
            Self::Screen => {
                pen.closed(&[(2.6, 3.6), (21.4, 3.6), (21.4, 16.4), (2.6, 16.4)]);
                pen.line(&[(12.0, 16.4), (12.0, 20.8)]);
                pen.line(&[(7.6, 20.8), (16.4, 20.8)]);
            }
            Self::Moon => pen.draw(LINE, false, |p| {
                p.move_to(20.6, 14.4);
                p.cubic_to(19.0, 18.5, 15.0, 21.1, 10.6, 20.6);
                p.cubic_to(5.7, 20.0, 2.6, 15.7, 3.0, 10.9);
                p.cubic_to(3.4, 7.1, 6.0, 4.1, 9.6, 3.1);
                p.cubic_to(8.4, 6.6, 9.3, 10.4, 11.8, 12.7);
                p.cubic_to(14.2, 14.9, 17.4, 15.4, 20.6, 14.4);
                p.close();
            }),
            Self::Sun => {
                pen.dot(12.0, 12.0, 5.0);
                for n in 0..8u8 {
                    let angle = (f32::from(n) * 45.0).to_radians();
                    let (x, y) = (angle.cos(), angle.sin());
                    pen.line(&[
                        (12.0 + 8.6 * x, 12.0 + 8.6 * y),
                        (12.0 + 10.4 * x, 12.0 + 10.4 * y),
                    ]);
                }
            }
            Self::Undo => {
                pen.line(&[(9.0, 4.4), (3.6, 9.4), (9.0, 14.4)]);
                pen.draw(LINE, false, |p| {
                    p.move_to(4.2, 9.4);
                    p.line_to(14.6, 9.4);
                    p.cubic_to(22.6, 9.4, 22.6, 19.8, 14.6, 19.8);
                    p.line_to(10.4, 19.8);
                });
            }
            Self::Shape => {
                pen.line(&[(3.4, 6.0), (9.4, 12.0), (3.4, 18.0)]);
                pen.line(&[(12.2, 18.4), (20.8, 18.4)]);
            }
            Self::Pieces => {
                for (x, y, w) in [(2.6, 4.2, 8.4), (13.4, 4.2, 8.0), (2.6, 14.0, 13.0)] {
                    pen.closed(&[(x, y), (x + w, y), (x + w, y + 5.8), (x, y + 5.8)]);
                }
            }
            Self::Palette => {
                pen.draw(LINE, false, |p| {
                    p.move_to(12.0, 2.6);
                    p.cubic_to(17.0, 8.2, 19.4, 11.6, 19.4, 14.4);
                    p.cubic_to(19.4, 18.4, 16.2, 21.4, 12.0, 21.4);
                    p.cubic_to(7.8, 21.4, 4.6, 18.4, 4.6, 14.4);
                    p.cubic_to(4.6, 11.6, 7.0, 8.2, 12.0, 2.6);
                    p.close();
                });
                pen.draw(LINE, false, |p| arc(p, (12.0, 14.2), 3.6, 90.0, 180.0));
            }
            Self::Past => {
                pen.line(&[(20.4, 4.4), (20.4, 13.4), (4.6, 13.4)]);
                pen.line(&[(9.6, 8.2), (4.2, 13.4), (9.6, 18.6)]);
            }
            Self::Line => {
                pen.line(&[(2.8, 12.0), (8.0, 12.0)]);
                pen.line(&[(11.4, 12.0), (14.0, 12.0)]);
                pen.line(&[(17.4, 12.0), (21.2, 12.0)]);
                pen.line(&[(2.8, 5.6), (13.0, 5.6)]);
                pen.line(&[(16.4, 5.6), (21.2, 5.6)]);
                pen.line(&[(2.8, 18.4), (6.0, 18.4)]);
                pen.line(&[(9.4, 18.4), (18.0, 18.4)]);
            }
            Self::Tools => {
                pen.draw(LINE, false, |p| {
                    p.move_to(20.4, 7.4);
                    p.cubic_to(21.6, 11.4, 18.0, 14.8, 14.0, 13.6);
                    p.line_to(7.4, 20.2);
                    p.cubic_to(5.2, 22.0, 2.2, 19.0, 4.0, 16.8);
                    p.line_to(10.6, 10.2);
                    p.cubic_to(9.4, 6.2, 12.8, 2.6, 16.8, 3.8);
                    p.line_to(13.8, 6.8);
                    p.line_to(14.4, 9.8);
                    p.line_to(17.4, 10.4);
                    p.close();
                });
            }
            Self::Search => {
                pen.ring(10.4, 10.4, 6.8);
                pen.line(&[(15.6, 15.6), (20.8, 20.8)]);
            }
            Self::Plus => {
                pen.line(&[(12.0, 4.6), (12.0, 19.4)]);
                pen.line(&[(4.6, 12.0), (19.4, 12.0)]);
            }
            Self::Up => pen.line(&[(5.5, 15.0), (12.0, 8.5), (18.5, 15.0)]),
            Self::Down => pen.line(&[(5.5, 9.0), (12.0, 15.5), (18.5, 9.0)]),
            Self::Grip => {
                for y in [5.4, 12.0, 18.6] {
                    pen.dot(8.6, y, 1.7);
                    pen.dot(15.4, y, 1.7);
                }
            }
            Self::Sliders => {
                pen.line(&[(2.8, 7.6), (11.4, 7.6)]);
                pen.line(&[(18.4, 7.6), (21.2, 7.6)]);
                pen.ring(14.9, 7.6, 2.6);
                pen.line(&[(2.8, 16.4), (5.6, 16.4)]);
                pen.line(&[(12.6, 16.4), (21.2, 16.4)]);
                pen.ring(9.1, 16.4, 2.6);
            }
            Self::Piece => {
                pen.closed(&[(4.0, 7.0), (20.0, 7.0), (20.0, 17.0), (4.0, 17.0)]);
            }
            Self::Nothing => {
                pen.ring(12.0, 12.0, 8.2);
                pen.line(&[(6.4, 17.6), (17.6, 6.4)]);
            }
            Self::One => {
                pen.line(&[(2.6, 9.0), (5.6, 12.0), (2.6, 15.0)]);
                pen.line(&[(9.4, 12.0), (15.0, 12.0)]);
                pen.line(&[(19.0, 12.0), (21.4, 12.0)]);
            }
            Self::Above | Self::Below => {
                let (full, short) = if self == Self::Above {
                    (6.6, 16.4)
                } else {
                    (17.4, 7.6)
                };
                pen.line(&[(2.6, full), (11.0, full)]);
                pen.line(&[(15.6, full), (21.4, full)]);
                pen.line(&[(2.6, short - 3.0), (5.6, short), (2.6, short + 3.0)]);
                pen.line(&[(9.4, short), (14.0, short)]);
            }
            Self::Minus => pen.line(&[(4.6, 12.0), (19.4, 12.0)]),
            Self::Trash => {
                pen.line(&[(3.6, 6.4), (20.4, 6.4)]);
                pen.line(&[(9.2, 6.2), (9.2, 3.0), (14.8, 3.0), (14.8, 6.2)]);
                pen.line(&[(5.8, 6.6), (6.8, 20.8), (17.2, 20.8), (18.2, 6.6)]);
                pen.line(&[(12.0, 10.6), (12.0, 16.6)]);
            }
            Self::Pencil => {
                pen.closed(&[
                    (4.0, 20.0),
                    (4.8, 15.6),
                    (15.8, 4.6),
                    (19.4, 8.2),
                    (8.4, 19.2),
                ]);
                pen.line(&[(13.4, 7.0), (17.0, 10.6)]);
            }
            Self::Ended => {
                pen.line(&[(2.4, 8.6), (5.8, 12.0), (11.6, 5.2)]);
                pen.line(&[(13.4, 12.4), (21.2, 20.2)]);
                pen.line(&[(21.2, 12.4), (13.4, 20.2)]);
            }
            Self::Check => pen.line(&[(5.0, 12.6), (10.0, 17.4), (19.2, 7.2)]),
            Self::Picture => {
                pen.closed(&[(3.0, 3.6), (21.0, 3.6), (21.0, 20.4), (3.0, 20.4)]);
                pen.draw(0.0, false, |p| {
                    polyline(
                        p,
                        &[
                            (5.6, 17.4),
                            (9.4, 11.6),
                            (12.4, 15.2),
                            (15.2, 12.2),
                            (18.4, 17.4),
                        ],
                    );
                    p.close();
                });
            }
        }
        pen.parts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_drawing_is_inside_its_box() {
        use Icon::*;
        for icon in [
            Ghost, Reset, Close, Back, Forward, Eye, Hidden, Result, Machine, Folder, Git, Vpn,
            Target, Screen, Moon, Sun, Picture, Undo, Shape, Pieces, Palette, Past, Line, Tools,
            Search, Plus, Up, Down, Grip, Sliders, Piece, Nothing, One, Above, Below, Minus, Trash,
            Check, Pencil, Ended,
        ] {
            let parts = icon.parts();
            assert!(!parts.is_empty(), "{icon:?}");
            for part in parts.iter().filter(|p| !p.cut) {
                let (b, half) = (part.path.bounds(), part.width / 2.0);
                let inside = b.left() - half >= -0.5
                    && b.top() - half >= -0.5
                    && b.right() + half <= 24.5
                    && b.bottom() + half <= 24.5;
                assert!(inside, "{icon:?}: {b:?}");
            }
        }
    }
}
