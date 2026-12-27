//! The window without a screen: what each control writes, the keyboard, and
//! what is drawn.

#![allow(clippy::unwrap_used, clippy::panic)]

use nosh_config::describe::Part;
use nosh_config::section::Piece;
use nosh_config::section::piece::PIECES;
use nosh_config::{File, Mode, Store};
use nosh_preview::{Editor, menu};
use nosh_window::fonts::Fonts;
use nosh_window::layout::{Id, LEAST_SIZE, SIZE};
use nosh_window::{App, Frame, Key, Mods, Reply, still};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

struct Desk {
    dir: PathBuf,
    app: App,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

const PLAIN: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
};
const CTRL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};
const ALT: Mods = Mods { alt: true, ..PLAIN };

impl Desk {
    /// `None` on a machine without fonts.
    fn new(text: &str) -> Option<Self> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("nosh-desk-{}-{number}", std::process::id()));
        std::fs::create_dir_all(dir.join("nosh")).unwrap();
        let path = dir.join("nosh/config.toml");
        std::fs::write(&path, text).unwrap();
        let Some(fonts) = Fonts::new() else {
            eprintln!("skipped: there is no font to write with");
            return None;
        };
        let editor = Editor::new(File::open(&path).unwrap());
        let app = App::new(editor, Store::new(Some(path)), Some(Mode::Dark), fonts);
        Some(Self { dir, app })
    }

    fn file(&self) -> String {
        std::fs::read_to_string(self.dir.join("nosh/config.toml")).unwrap()
    }

    /// Goes to where it is, as a person would, and presses it.
    fn click(&mut self, id: Id) -> Reply {
        let there = |desk: &Self| {
            let rect = desk.app.layout.rect(id).unwrap_or_else(|| panic!("{id:?}"));
            rect.center()
        };
        self.app
            .wheel(self.app.layout.scroll_to(id) - self.app.layout.scroll);
        let (x, y) = there(self);
        self.app.point(x, y);
        assert_eq!(self.app.press(), Reply::Nothing);
        let reply = self.app.release();
        self.app.leave();
        reply
    }

    /// From one place to another, without letting go before `last`.
    fn drag(&mut self, id: Id, to: (f32, f32), last: impl FnOnce(&mut App)) {
        let (x, y) = self.app.layout.rect(id).unwrap().center();
        self.app.point(x, y);
        self.app.press();
        self.app.point(x + 2.0, y);
        assert!(self.app.dragged().is_none(), "a hand that shakes");
        self.app.point(to.0, to.1);
        assert!(self.app.dragged().is_some());
        last(&mut self.app);
        self.app.release();
        self.app.leave();
    }

    fn center(&self, id: Id) -> (f32, f32) {
        self.app.layout.rect(id).unwrap().center()
    }

    /// The answer of a key of the part that is open.
    fn answer(&self, key: &str, value: &str) -> Id {
        let asks = &self.app.asks;
        let ask = asks.iter().position(|a| a.key == key).unwrap();
        let is = |a: &nosh_preview::menu::Answer| a.value.as_deref() == Some(value);
        Id::Choice(ask, asks[ask].answers().iter().position(is).unwrap())
    }

    fn key(&mut self, key: Key) -> Reply {
        self.app.key(key, PLAIN)
    }
}

const UNDO: Key = Key::Letter('z');

/// Every answer of every part: what it writes, and that Ctrl+Z and the button
/// of the header leave the file as it was.
#[test]
fn each_answer_writes_its_key() {
    let start = "# Mine.\nfuture = 1\n";
    let Some(mut desk) = Desk::new(start) else {
        return;
    };
    let mut seen = 0;
    for part in menu::parts().filter(|p| *p != Part::Pieces) {
        desk.app.show(part);
        if desk.app.layout.rect(Id::More).is_some() {
            desk.click(Id::More);
            assert!(desk.app.more);
        }
        let all: Vec<(String, usize, usize, Option<usize>)> = desk
            .app
            .asks
            .iter()
            .enumerate()
            .flat_map(|(n, ask)| {
                (0..ask.answers().len()).map(move |at| (ask.key.clone(), n, at, ask.now))
            })
            .collect();
        for (key, n, at, now) in all {
            let id = Id::Choice(n, at);
            let title = desk.app.asks[n].answers()[at].value.clone().unwrap();
            let what = format!("{key} = {title}");
            assert!(!desk.app.enabled(Id::Reset), "before {what}");
            desk.click(id);
            if now == Some(at) {
                assert_eq!(desk.file(), start, "{what} is what there was");
                continue;
            }
            let file = desk.file();
            assert!(file.starts_with(start), "{what}: {file}");
            let wrote = file[start.len()..].trim_end();
            let plain = wrote.replace('"', "");
            assert_eq!(plain, what);
            assert!(desk.app.chosen(desk.answer(&key, &title)));
            desk.click(Id::Undo);
            assert_eq!(desk.file(), start, "{what} undone");
            desk.app.show(part);
            if !desk.app.more && desk.app.layout.rect(id).is_none() {
                desk.click(Id::More);
            }
            desk.click(id);
            desk.click(Id::Reset);
            assert_eq!(desk.file(), start, "{what} back to nosh's own");
            desk.app.key(UNDO, CTRL);
            desk.app.key(UNDO, CTRL);
            assert_eq!(desk.file(), start);
            seen += 1;
        }
    }
    assert!(seen > 40, "{seen}");
}

#[test]
fn any_accent_has_every_way_to_color_a_line() {
    let Some(mut desk) = Desk::new("accent = \"blue\"\n") else {
        return;
    };
    desk.app.show(Part::Line);
    desk.click(desk.answer("commands", "off"));
    assert!(desk.file().contains("commands = \"off\""));
    desk.app.show(Part::Palette);
    desk.click(desk.answer("accent", "teal"));
    desk.app.show(Part::Line);
    assert!(desk.app.chosen(desk.answer("commands", "off")));
}

/// What is under the pointer is tried in the terminal, and nothing is written.
#[test]
fn the_terminal_shows_what_is_pointed_at() {
    let Some(mut desk) = Desk::new("") else {
        return;
    };
    let layout = |desk: &Desk| desk.app.seen().config.prompt.layout.name();
    let (x, y) = desk.center(desk.answer("layout", "islands"));
    desk.app.point(x, y);
    assert_eq!(layout(&desk), "islands");
    assert_eq!(desk.file(), "");
    desk.app.leave();
    assert_eq!(layout(&desk), "classic");
    desk.app.show(Part::Pieces);
    let out = desk.app.layout.moving.iter().find_map(|t| match t.id {
        Id::Add(piece) => Some(piece),
        _ => None,
    });
    let piece = out.unwrap();
    let (x, y) = desk.center(Id::Add(piece));
    desk.app.point(x, y);
    assert!(desk.app.seen().config.prompt.wanted().contains(&piece));
    assert!(!desk.app.config().prompt.wanted().contains(&piece));
    // The keyboard does the same.
    desk.app.leave();
    desk.app.show(Part::Shape);
    desk.app.focus = None;
    desk.key(Key::Tab);
    desk.key(Key::Tab);
    desk.key(Key::Right);
    assert_eq!(layout(&desk), "side");
    assert_eq!(desk.file(), "");
}

#[test]
fn a_piece_is_taken_to_another_place() {
    let Some(mut desk) = Desk::new("") else {
        return;
    };
    desk.app.show(Part::Pieces);
    let sides = |desk: &Desk| menu::sides(desk.app.config());
    // The tunnel to the left, between the folder and git.
    let (x, y) = desk.center(Id::Piece(Piece::Git));
    desk.drag(Id::Piece(Piece::Vpn), (x, y - 6.0), |_| ());
    let left = [Piece::Machine, Piece::Dir, Piece::Vpn, Piece::Git];
    assert_eq!(sides(&desk)[0], left);
    let file =
        "left = [\"machine\", \"dir\", \"vpn\", \"git\"]\nright = [\"result\", \"target\"]\n";
    assert_eq!(desk.file(), file);
    // Let go where there is no list, or with Escape, it goes back.
    let up = desk.app.layout.terminal.center();
    desk.drag(Id::Piece(Piece::Vpn), up, |_| ());
    assert_eq!(desk.file(), file);
    let (x, y) = desk.center(Id::Piece(Piece::Target));
    desk.drag(Id::Piece(Piece::Vpn), (x, y), |app| {
        assert_eq!(app.key(Key::Escape, PLAIN), Reply::Nothing);
    });
    assert_eq!(desk.file(), file);
    // Over the ones that are out, it goes out.
    let below = desk.center(Id::Search);
    desk.drag(Id::Piece(Piece::Git), below, |_| ());
    assert!(!desk.app.config().prompt.wanted().contains(&Piece::Git));
    // And one that is out goes in where it is let go.
    let spare = |t: &&nosh_window::layout::Target| matches!(t.id, Id::Add(_));
    let id = desk.app.layout.moving.iter().find(spare).unwrap().id;
    let Id::Add(piece) = id else { panic!() };
    let (x, y) = desk.center(Id::Piece(Piece::Machine));
    desk.drag(id, (x, y - 6.0), |_| ());
    assert_eq!(sides(&desk)[0][0], piece);
}

#[test]
fn a_piece_has_its_own_things() {
    let Some(mut desk) = Desk::new("right = [\"time\"]\n") else {
        return;
    };
    let start = desk.file();
    desk.app.show(Part::Pieces);
    desk.click(Id::Piece(Piece::Time));
    assert_eq!(desk.app.open, Some(Piece::Time));
    desk.click(desk.answer("piece.time.seconds", "true"));
    assert_eq!(
        desk.file(),
        format!("{start}\n[piece.time]\nseconds = true\n")
    );
    // Its own reset takes only what is of it.
    desk.click(Id::Reset);
    assert_eq!(desk.file(), start);
    desk.click(Id::Side(0));
    assert!(menu::sides(desk.app.config())[0].contains(&Piece::Time));
    desk.click(Id::Raise(Piece::Time));
    let left = &menu::sides(desk.app.config())[0];
    assert_ne!(left.last(), Some(&Piece::Time), "{left:?}");
    assert_eq!(desk.key(Key::Escape), Reply::Nothing);
    assert_eq!(desk.app.open, None);
    assert_eq!(desk.app.focus, Some(Id::Piece(Piece::Time)));
    desk.click(Id::Out(Piece::Time));
    assert!(!desk.app.config().prompt.wanted().contains(&Piece::Time));
    // Every piece can be opened and drawn.
    for (_, piece) in PIECES {
        desk.app.enter(Some(*piece));
        still::still(&mut desk.app);
    }
}

#[test]
fn everything_can_be_done_with_the_keyboard() {
    let Some(mut desk) = Desk::new("") else {
        return;
    };
    // Tab goes through every group once and comes back.
    let mut sheets: Vec<(Part, Option<Piece>)> = menu::parts().map(|p| (p, None)).collect();
    sheets.push((Part::Pieces, Some(Piece::Dir)));
    for (part, piece) in sheets {
        desk.app.show(part);
        desk.app.enter(piece);
        desk.app.more = true;
        desk.app.enter(piece);
        desk.app.focus = None;
        let mut groups = Vec::new();
        loop {
            desk.key(Key::Tab);
            let group = desk
                .app
                .layout
                .target(desk.app.focus.unwrap())
                .unwrap()
                .group;
            if groups.contains(&group) {
                break;
            }
            groups.push(group);
        }
        let all = desk.app.layout.moving.clone();
        let stops = all
            .iter()
            .filter(|t| t.id.stops() && desk.app.enabled(t.id));
        let stops: Vec<_> = stops.copied().collect();
        for target in &stops {
            assert!(groups.contains(&target.group), "{:?}", target.id);
        }
        // And the arrows, through every one of a group.
        for target in &stops {
            let first = stops.iter().find(|t| t.group == target.group).unwrap();
            desk.app.focus = Some(first.id);
            desk.app.focus_seen = true;
            for key in [Key::Right, Key::Down] {
                for _ in 0..16 {
                    if desk.app.focus == Some(target.id) {
                        break;
                    }
                    desk.key(key);
                }
                if desk.app.focus != Some(target.id) {
                    desk.app.focus = Some(first.id);
                }
            }
            assert_eq!(desk.app.focus, Some(target.id));
        }
    }
    assert_eq!(desk.file(), "", "to look is not to choose");
}

#[test]
fn a_piece_moves_with_the_keyboard() {
    let Some(mut desk) = Desk::new("") else {
        return;
    };
    desk.app.show(Part::Pieces);
    desk.app.focus = Some(Id::Piece(Piece::Vpn));
    desk.app.focus_seen = true;
    desk.app.key(Key::Left, ALT);
    assert_eq!(menu::sides(desk.app.config())[0][1], Piece::Vpn);
    desk.app.key(Key::Down, ALT);
    let left = [Piece::Machine, Piece::Dir, Piece::Vpn, Piece::Git];
    assert_eq!(menu::sides(desk.app.config())[0], left);
    assert_eq!(desk.app.focus, Some(Id::Piece(Piece::Vpn)));
    desk.key(Key::Right);
    assert_eq!(desk.app.focus, Some(Id::Piece(Piece::Target)));
    desk.key(Key::Delete);
    assert!(!desk.app.config().prompt.wanted().contains(&Piece::Target));
    assert_eq!(desk.app.focus, Some(Id::Piece(Piece::Result)));
    // Any letter looks for one, and Enter goes to it and puts it in.
    for c in "target".chars() {
        desk.key(Key::Letter(c));
    }
    assert_eq!(desk.app.search, "target");
    desk.key(Key::Enter);
    assert_eq!(desk.app.focus, Some(Id::Add(Piece::Target)));
    desk.key(Key::Enter);
    assert!(desk.app.config().prompt.wanted().contains(&Piece::Target));
    assert_eq!(desk.key(Key::Escape), Reply::Nothing, "the search first");
    assert_eq!(desk.key(Key::Escape), Reply::Close);
    for _ in 0..4 {
        desk.app.key(UNDO, CTRL);
    }
    assert_eq!(desk.file(), "", "as it was");
    desk.app.key(Key::Tab, CTRL);
    assert_eq!(desk.app.part, Part::Palette);
}

#[test]
fn a_file_changed_by_somebody_else_is_followed() {
    let Some(mut desk) = Desk::new("") else {
        return;
    };
    let path = desk.dir.join("nosh/config.toml");
    std::fs::write(&path, "layout = \"above\"\nmark = \"logo\"\n").unwrap();
    desk.app.reload();
    let above = desk.answer("layout", "above");
    assert!(desk.app.chosen(above) && desk.app.chosen(desk.answer("mark", "logo")));
    std::fs::write(&path, "layout = \n").unwrap();
    desk.app.reload();
    assert!(desk.app.editor.trouble().is_some());
    desk.click(desk.answer("layout", "side"));
    assert_eq!(desk.file(), "layout = \n", "what is broken is not touched");
    assert!(desk.app.chosen(above));
    // The bar has another accent.
    std::fs::write(&path, "").unwrap();
    std::fs::create_dir_all(desk.dir.join("nosbar")).unwrap();
    let bar = desk.dir.join("nosbar/settings.toml");
    std::fs::write(bar, "[notch]\naccent = \"teal\"\n").unwrap();
    desk.app.reload();
    assert_eq!(desk.app.tones.accent.to_string(), "#3fd0bd");
}

/// Around the window there is its shadow, and none of its insides.
#[test]
fn it_never_draws_out_of_itself() {
    let Some(mut desk) = Desk::new("") else {
        return;
    };
    for (width, height, scale) in [
        (480.0, 560.0, 1.0),
        (620.0, 600.0, 1.25),
        (950.0, 500.0, 1.6),
    ] {
        for page in [Part::Shape, Part::Pieces, Part::Palette] {
            desk.app.resize((width, height), scale);
            desk.app.show(page);
            for down in 0..12 {
                let real = |v: f32| (v * scale).round() as usize;
                let (w, h, air) = (real(width), real(height), 50);
                let (wide, tall) = (w + 2 * air, h + 2 * air);
                let mut pixels = vec![77u8; wide * tall * 4];
                let origin = (air as i32, air as i32);
                desk.app
                    .draw(&mut pixels, wide as u32, origin, Frame::Round);
                for (n, pixel) in pixels.as_chunks::<4>().0.iter().enumerate() {
                    let (x, y) = (n % wide, n / wide);
                    let inside = (air..air + w).contains(&x) && (air..air + h).contains(&y);
                    assert!(
                        inside || *pixel == [77; 4],
                        "{x},{y} at {width}x{height}, {down}"
                    );
                }
                desk.app.point(100.0, height - 100.0);
                desk.app.wheel(90.0);
            }
        }
    }
}

#[test]
fn any_size_and_scale_can_be_drawn() {
    let Some(mut desk) = Desk::new("") else {
        return;
    };
    for size in [
        SIZE,
        LEAST_SIZE,
        (1.0, 1.0),
        (90.0, 60.0),
        (300.0, 2000.0),
        (901.0, 200.0),
    ] {
        for scale in [1.0, 1.25, 160.0 / 120.0, 1.6, 2.0] {
            for page in [Part::Shape, Part::Pieces, Part::Palette] {
                desk.app.resize(size, scale);
                desk.app.show(page);
                desk.key(Key::Tab);
                let (width, height, pixels) = still::still(&mut desk.app);
                assert_eq!(pixels.len(), (width * height * 4) as usize);
            }
        }
    }
}

/// The chosen ones are full of the accent, in the place where they are.
#[test]
fn the_colors_are_those_of_the_design() {
    for (system, accent, pane, terminal) in [
        (
            "dark",
            [0xf7, 0x5e, 0x7d],
            [0x16, 0x17, 0x18],
            [0x16, 0x18, 0x1d],
        ),
        (
            "light",
            [0xd1, 0x1f, 0x42],
            [0xef, 0xf1, 0xf4],
            [0xfa, 0xfa, 0xfb],
        ),
    ] {
        let Some(mut desk) = Desk::new(&format!("theme = \"{system}\"\n")) else {
            return;
        };
        desk.app.resize(SIZE, 1.25);
        let (width, _, pixels) = still::still(&mut desk.app);
        let at = |x: f32, y: f32| {
            let (x, y) = ((x * 1.25) as usize, (y * 1.25) as usize);
            let n = (y * width as usize + x) * 4;
            [pixels[n], pixels[n + 1], pixels[n + 2]]
        };
        let layout = &desk.app.layout;
        let part = layout.rect(Id::Part(Part::Shape)).unwrap();
        assert_eq!(at(part.x + 20.0, part.y + 6.0), accent);
        let card = layout.cards[0];
        assert_eq!(at(card.x + 20.0, card.y + 6.0), pane);
        let chosen = layout.rect(Id::Choice(0, 0)).unwrap();
        assert_eq!(at(chosen.x + 3.0, chosen.y + 28.0), accent);
        assert_eq!(
            at(
                layout.terminal.right() - 30.0,
                layout.terminal.bottom() - 20.0
            ),
            terminal
        );
        assert_eq!(pixels[3], 0, "nothing out of the round corner");
    }
}
