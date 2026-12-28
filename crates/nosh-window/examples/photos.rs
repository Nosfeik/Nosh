//! The window without opening it, used by a hand that follows a script:
//!
//! `photos FILE.png CONFIG.toml [--size 1100x820] [--scale 1.25]
//! [--system light] [--still] STEP...`
//!
//! Leaves a picture of how it ends. With `--film 60` it writes instead every
//! frame of it, so many by second, as `rgba` pixels in its output: for
//! `ffmpeg -f rawvideo -pix_fmt rgba -s WIDTHxHEIGHT -r 60 -i -`.
//!
//! The settings in CONFIG are changed, as the window would. The steps:
//!
//! - `click:WHAT`, `point:WHAT`, `down:WHAT` and `up`
//! - `move:X,Y`, or `move:WHAT`, with the button as it is
//! - `type:TEXT`, `key:enter`, `key:alt+left`, `scroll:200`, `wait:0.5`
//! - `leave`: the pointer goes out of the window
//!
//! WHAT is `toggle:vpn`, `piece:vpn`, `off:vpn`, `choice:joint:bar`,
//! `field:joint`, `switch:bat`, `place:colors`, `tab:1`, `search`, `more`,
//! `undo`, `close`, or a point, `x,y`.

#![allow(clippy::expect_used, clippy::panic)]

use nosh_config::section::Piece;
use nosh_config::{File, Mode, Store};
use nosh_preview::Editor;
use nosh_window::fonts::Fonts;
use nosh_window::layout::{Id, Look, PLACES};
use nosh_window::{App, Key, Mods, still};
use std::io::Write;
use std::path::PathBuf;
use tiny_skia::{FillRule, Paint, PathBuilder, PixmapMut, Stroke, Transform};

struct Hand {
    app: App,
    now: f64,
    at: (f32, f32),
    out: bool,
    down: bool,
    /// Frames by second, when it is a film.
    film: Option<f64>,
    last: (u32, u32, Vec<u8>),
    /// How long each frame took.
    took: Vec<std::time::Duration>,
}

impl Hand {
    fn frame(&mut self) {
        self.app.tick(self.now);
        if self.app.dirty || self.last.2.is_empty() {
            let start = std::time::Instant::now();
            self.last = still::still(&mut self.app);
            self.took.push(start.elapsed());
        }
    }

    /// Lets time go by.
    fn wait(&mut self, seconds: f64) {
        let step = 1.0 / self.film.unwrap_or(60.0);
        let count = (seconds / step).round().max(1.0) as usize;
        for _ in 0..count {
            self.now += step;
            self.frame();
            if self.film.is_some() {
                let (wide, tall, mut pixels) = self.last.clone();
                if !self.out {
                    arrow(
                        &mut pixels,
                        (wide, tall),
                        self.at,
                        self.app.scale,
                        self.down,
                    );
                }
                let mut out = std::io::stdout().lock();
                out.write_all(&pixels).expect("somebody to read it");
            }
        }
    }

    /// The hand goes there as a hand does: it starts and ends slowly.
    fn go(&mut self, to: (f32, f32)) {
        let from = self.at;
        let far = (to.0 - from.0).hypot(to.1 - from.1);
        let long = if self.film.is_some() {
            f64::from(0.28 + far / 1400.0)
        } else {
            0.05
        };
        let step = 1.0 / self.film.unwrap_or(60.0);
        let count = (long / step).ceil() as usize;
        for n in 1..=count {
            let part = n as f32 / count as f32;
            let part = part * part * (3.0 - 2.0 * part);
            self.at = (
                from.0 + (to.0 - from.0) * part,
                from.1 + (to.1 - from.1) * part,
            );
            self.out = false;
            self.app.point(self.at.0, self.at.1);
            self.wait(step);
        }
    }

    fn place(&mut self, what: &str) -> (f32, f32) {
        if let Some((x, y)) = what.split_once(',') {
            let number = |t: &str| t.parse::<f32>().expect("a number");
            return (number(x), number(y));
        }
        let id = self.id(what);
        let layout = &self.app.layout;
        let by = layout.scroll_to(id) - layout.scroll;
        if by != 0.0 {
            self.app.wheel(by);
            self.wait(0.2);
        }
        let rect = self.app.layout.rect(id);
        rect.unwrap_or_else(|| panic!("{what} is not there"))
            .center()
    }

    fn id(&self, what: &str) -> Id {
        let mut parts = what.splitn(3, ':');
        let (kind, name) = (
            parts.next().unwrap_or_default(),
            parts.next().unwrap_or_default(),
        );
        let value = parts.next().unwrap_or_default();
        let piece = || Piece::named(name).expect("a piece");
        let field = || {
            let mut all = self.app.controls.iter();
            let found = all.position(|c| {
                (c.ask.key == name || c.ask.key.ends_with(&format!(".{name}")))
                    && c.look == Look::Field
            });
            found.expect("a field")
        };
        match kind {
            "toggle" => Id::Toggle(piece()),
            "piece" => Id::Piece(piece()),
            "off" => Id::Off(piece()),
            "own" => Id::Own(piece()),
            "field" => Id::Field(field()),
            "switch" => {
                let all = &self.app.controls;
                let at = all.iter().position(|c| c.ask.key.ends_with(name));
                Id::Switch(at.expect("a switch"))
            }
            "choice" => {
                let all = self.app.controls.iter().enumerate();
                let mut mine = all
                    .filter(|(_, c)| c.ask.key == name || c.ask.key.ends_with(&format!(".{name}")));
                let is = |v: &Option<String>| v.as_deref().unwrap_or("own") == value;
                let found = mine.find_map(|(n, c)| {
                    let at = c.ask.answers().iter().position(|a| is(&a.value))?;
                    Some(Id::Choice(n, at))
                });
                found.expect("an answer")
            }
            "place" => {
                let names = ["prompt", "colors", "commands", "tools"];
                let at = names.iter().position(|n| *n == name).expect("a place");
                Id::Place(PLACES[at])
            }
            "tab" => Id::Tab(name.parse().expect("a number")),
            "search" => Id::Search,
            "more" => Id::More,
            "rest" => Id::Rest,
            "clear" => Id::Clear,
            "reset" => Id::Reset,
            "undo" => Id::Undo,
            "close" => Id::Close,
            _ => panic!("{what}?"),
        }
    }

    fn step(&mut self, step: &str) {
        let (verb, what) = step.split_once(':').unwrap_or((step, ""));
        let press = |hand: &mut Self| {
            hand.down = true;
            hand.app.press();
            hand.wait(0.08);
        };
        match verb {
            "click" => {
                let to = self.place(what);
                self.go(to);
                self.wait(0.1);
                press(self);
                self.step("up");
            }
            "point" | "move" => {
                let to = self.place(what);
                self.go(to);
            }
            "down" => {
                let to = self.place(what);
                self.go(to);
                press(self);
            }
            "up" => {
                self.down = false;
                self.app.release();
                self.wait(0.05);
            }
            "leave" => {
                self.out = true;
                self.app.leave();
                self.wait(0.05);
            }
            "wait" => self.wait(what.parse().expect("seconds")),
            "scroll" => {
                self.app.wheel(what.parse().expect("a number"));
                self.wait(0.2);
            }
            "type" => {
                for c in what.chars() {
                    let key = if c == ' ' { Key::Space } else { Key::Letter(c) };
                    self.app.key(key, Mods::default());
                    self.wait(0.09);
                }
            }
            "key" => {
                let mut mods = Mods::default();
                let mut name = what;
                while let Some((first, rest)) = name.split_once('+') {
                    match first {
                        "alt" => mods.alt = true,
                        "ctrl" => mods.ctrl = true,
                        _ => mods.shift = true,
                    }
                    name = rest;
                }
                let key = match name {
                    "tab" => Key::Tab,
                    "left" => Key::Left,
                    "right" => Key::Right,
                    "up" => Key::Up,
                    "down" => Key::Down,
                    "enter" => Key::Enter,
                    "escape" => Key::Escape,
                    "space" => Key::Space,
                    "delete" => Key::Delete,
                    "backspace" => Key::Backspace,
                    name => Key::Letter(name.chars().next().expect("a key")),
                };
                self.app.key(key, mods);
                self.wait(0.12);
            }
            _ => panic!("{step}?"),
        }
    }
}

/// The pointer, which the compositor draws and a film would not have.
fn arrow(pixels: &mut [u8], (wide, tall): (u32, u32), at: (f32, f32), scale: f32, down: bool) {
    let Some(mut map) = PixmapMut::from_bytes(pixels, wide, tall) else {
        return;
    };
    let mut path = PathBuilder::new();
    for (n, (x, y)) in [
        (0.0, 0.0),
        (0.0, 17.0),
        (4.2, 13.4),
        (7.0, 19.4),
        (10.0, 18.0),
        (7.2, 12.2),
        (12.6, 11.8),
    ]
    .into_iter()
    .enumerate()
    {
        if n == 0 {
            path.move_to(x, y);
        } else {
            path.line_to(x, y);
        }
    }
    path.close();
    let Some(path) = path.finish() else { return };
    let size = scale * if down { 1.15 } else { 1.3 };
    let place = Transform::from_row(size, 0.0, 0.0, size, at.0 * scale, at.1 * scale);
    let mut paint = Paint {
        anti_alias: true,
        ..Paint::default()
    };
    paint.set_color_rgba8(10, 12, 16, 255);
    let stroke = Stroke {
        width: 2.6,
        ..Stroke::default()
    };
    map.stroke_path(&path, &paint, &stroke, place, None);
    paint.set_color_rgba8(255, 255, 255, 255);
    map.fill_path(&path, &paint, FillRule::Winding, place, None);
}

fn main() {
    let mut args = std::env::args().skip(1).collect::<Vec<String>>();
    let mut after = |name: &str| {
        let at = args.iter().position(|a| a == name)?;
        args.remove(at);
        Some(args.remove(at))
    };
    let (size, scale) = (after("--size"), after("--scale"));
    let system = match after("--system").as_deref() {
        Some("light") => Mode::Light,
        _ => Mode::Dark,
    };
    let film = after("--film").map(|n| n.parse().expect("a number"));
    let calm = args.iter().position(|a| a == "--still");
    let calm = calm.map(|at| args.remove(at)).is_some();
    let mut args = args.into_iter();
    let picture = PathBuf::from(args.next().expect("a name for the picture"));
    let config = PathBuf::from(args.next().expect("some settings"));

    let file = File::open(&config).expect("settings that can be read");
    let store = Store::new(Some(config));
    let fonts = Fonts::new().expect("some font");
    let mut app = App::new(Editor::new(file), store, Some(system), fonts);
    let size = size.map_or(app.size, |s| {
        let (w, h) = s.split_once('x').expect("two numbers");
        let number = |t: &str| t.parse().expect("a number");
        (number(w), number(h))
    });
    let scale = scale.map_or(1.25, |s| s.parse().expect("a scale"));
    app.resize(size, scale);
    app.animate(calm, None);
    let mut hand = Hand {
        at: (size.0 * 0.62, size.1 * 0.93),
        app,
        now: 0.0,
        out: true,
        down: false,
        film,
        last: (0, 0, Vec::new()),
        took: Vec::new(),
    };
    hand.wait(if film.is_some() { 0.2 } else { 2.0 });
    for step in args {
        hand.step(&step);
    }
    if film.is_none() {
        hand.wait(if hand.app.drag.is_some() { 0.3 } else { 2.0 });
    }
    hand.took.sort();
    let at = |part: usize| hand.took[(hand.took.len() - 1) * part / 100];
    let (half, most, worst) = (at(50), at(95), at(100));
    let count = hand.took.len();
    eprintln!("{count} frames: {half:?}, 95% under {most:?}, the slowest {worst:?}");
    // Without what a picture needs and a screen does not.
    let (wide, tall) = (hand.last.0, hand.last.1);
    let mut buffer = vec![0; wide as usize * tall as usize * 4];
    let mut alone: Vec<_> = (0..100)
        .map(|_| {
            let start = std::time::Instant::now();
            hand.app
                .draw(&mut buffer, wide, (0, 0), nosh_window::Frame::Round);
            start.elapsed()
        })
        .collect();
    alone.sort();
    eprintln!("only to draw it: {:?}", alone[50]);
    if film.is_some() {
        return;
    }
    let (width, height, pixels) = hand.last;
    let out = std::fs::File::create(&picture).expect("a place for the picture");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(out), width, height);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().expect("to write");
    writer.write_image_data(&pixels).expect("to write");
}
