//! Pictures of the window without opening it:
//!
//! `photos FILE.png [CONFIG.toml] [--part palette] [--piece time] [--more]
//! [--size 1120x820] [--scale 1.25] [--system light] [--keys "tab tab right"]
//! [--group 2] [--type word] [--point x,y] [--drag x,y] [--scroll 200]`
//!
//! With `--drag`, what is at `--point` is taken to that other point.

#![allow(clippy::expect_used)]

use nosh_config::describe::Part;
use nosh_config::section::Piece;
use nosh_config::{File, Mode, Store};
use nosh_preview::Editor;
use nosh_window::fonts::Fonts;
use nosh_window::{App, Key, Mods, still};
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let after = |name: &str| {
        let at = args.iter().position(|a| a == name)?;
        args.get(at + 1).cloned()
    };
    let picture = PathBuf::from(args.first().expect("a name for the picture"));
    let config = args.get(1).filter(|a| !a.starts_with("--"));
    let config = config.map_or_else(|| PathBuf::from("/nowhere/nosh/config.toml"), PathBuf::from);
    let system = match after("--system").as_deref() {
        Some("light") => Mode::Light,
        _ => Mode::Dark,
    };
    let file = File::open(&config).expect("settings that can be read");
    let store = Store::new(Some(config));
    let fonts = Fonts::new().expect("some font");
    let mut app = App::new(Editor::new(file), store, Some(system), fonts);
    let numbers = |text: String, by: char| {
        let (a, b) = text.split_once(by).expect("two numbers");
        let number = |t: &str| t.parse::<f32>().expect("a number");
        (number(a), number(b))
    };
    let size = after("--size").map_or(app.size, |s| numbers(s, 'x'));
    let scale = after("--scale").map_or(1.25, |s| s.parse().expect("a scale"));
    app.resize(size, scale);
    if let Some(name) = after("--part") {
        let parts = [
            ("shape", Part::Shape),
            ("pieces", Part::Pieces),
            ("palette", Part::Palette),
            ("past", Part::Past),
            ("line", Part::Line),
            ("tools", Part::Tools),
            ("terminal", Part::Terminal),
        ];
        let part = parts.iter().find(|p| p.0 == name).expect("a part");
        app.show(part.1);
    }
    if let Some(name) = after("--piece") {
        app.show(Part::Pieces);
        app.enter(Some(Piece::named(&name).expect("a piece")));
    }
    if args.iter().any(|a| a == "--more") {
        let id = nosh_window::layout::Id::More;
        app.wheel(1e6);
        if let Some(rect) = app.layout.rect(id) {
            let (x, y) = rect.center();
            app.point(x, y);
            app.press();
            app.release();
            app.leave();
        }
        app.wheel(-1e6);
    }
    if let Some(group) = after("--group") {
        app.show(Part::Pieces);
        app.look_in(group.parse().expect("a number"));
    }
    for c in after("--type").unwrap_or_default().chars() {
        app.key(Key::Letter(c), Mods::default());
    }
    for word in after("--keys").unwrap_or_default().split_whitespace() {
        let (mods, name) = match word.split_once('+') {
            Some(("alt", name)) => (
                Mods {
                    alt: true,
                    ..Mods::default()
                },
                name,
            ),
            Some(("shift", name)) => (
                Mods {
                    shift: true,
                    ..Mods::default()
                },
                name,
            ),
            _ => (Mods::default(), word),
        };
        let key = match name {
            "tab" => Key::Tab,
            "left" => Key::Left,
            "right" => Key::Right,
            "up" => Key::Up,
            "down" => Key::Down,
            _ => Key::Space,
        };
        app.key(key, mods);
    }
    if let Some(by) = after("--scroll") {
        app.wheel(by.parse().expect("a number"));
    }
    if let Some(point) = after("--point") {
        let (x, y) = numbers(point, ',');
        app.point(x, y);
        if let Some(to) = after("--drag") {
            let (x, y) = numbers(to, ',');
            app.press();
            app.point(x, y);
        }
    }
    let start = std::time::Instant::now();
    let (width, height, pixels) = still::still(&mut app);
    let first = start.elapsed();
    let start = std::time::Instant::now();
    still::still(&mut app);
    eprintln!("first {first:?}, again {:?}", start.elapsed());
    let out = std::fs::File::create(&picture).expect("a place for the picture");
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(out), width, height);
    encoder.set_color(png::ColorType::Rgba);
    let mut writer = encoder.write_header().expect("to write");
    writer.write_image_data(&pixels).expect("to write");
}
