//! The window without a screen: what each control writes, the keyboard, and
//! what is drawn.

#![allow(clippy::unwrap_used, clippy::panic)]

use nosh_config::section::Piece;
use nosh_config::{File, Mode, Store};
use nosh_preview::{Editor, Page};
use nosh_window::fonts::Fonts;
use nosh_window::layout::{Id, LEAST_SIZE, SIZE};
use nosh_window::{App, Ask, Frame, Key, Mods, still};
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

    fn click(&mut self, id: Id) -> Ask {
        let rect = self.app.layout.rect(id).unwrap_or_else(|| panic!("{id:?}"));
        let (x, y) = rect.center();
        self.app.point(x, y);
        assert_eq!(self.app.press(), Ask::Nothing);
        self.app.release()
    }

    fn key(&mut self, key: Key) -> Ask {
        self.app.key(key, PLAIN)
    }
}

/// Every control: what it writes, and that Ctrl+Z leaves the file as it was.
#[test]
fn each_control_writes_its_key() {
    let start = "# Mine.\nfuture = 1\n";
    let Some(mut desk) = Desk::new(start) else {
        return;
    };
    let pieces = |names: &str| format!("pieces = [{names}]");
    let all = [
        (Page::Shape, Id::Layout(1), "layout = \"side\"".to_owned()),
        (Page::Shape, Id::Layout(2), "layout = \"above\"".into()),
        (Page::Shape, Id::Layout(3), "layout = \"below\"".into()),
        (
            Page::Shape,
            Id::Piece(Piece::Git),
            pieces("\"result\", \"machine\", \"dir\", \"vpn\", \"target\""),
        ),
        (
            Page::Shape,
            Id::PieceForward(Piece::Result),
            pieces("\"machine\", \"result\", \"dir\", \"git\", \"vpn\", \"target\""),
        ),
        (
            Page::Shape,
            Id::PieceBack(Piece::Target),
            pieces("\"result\", \"machine\", \"dir\", \"git\", \"target\", \"vpn\""),
        ),
        (Page::Shape, Id::Past(1), "past = \"dot\"".into()),
        (Page::Shape, Id::Past(2), "past = \"time\"".into()),
        (Page::Shape, Id::Past(3), "past = \"none\"".into()),
        (Page::Shape, Id::Mark(1), "mark = \"logo\"".into()),
        (Page::Shape, Id::Mark(2), "mark = \"none\"".into()),
        (Page::Shape, Id::Spacing, "spacing = false".into()),
        (Page::Color, Id::Theme(1), "theme = \"dark\"".into()),
        (Page::Color, Id::Theme(2), "theme = \"light\"".into()),
        (Page::Color, Id::Accent(1), "accent = \"wallpaper\"".into()),
        (Page::Color, Id::Accent(3), "accent = \"blue\"".into()),
        (Page::Color, Id::Accent(11), "accent = \"slate\"".into()),
        (Page::Color, Id::Mine(1), "mine = \"sky\"".into()),
        (Page::Color, Id::Mine(4), "mine = \"purple\"".into()),
        (Page::Color, Id::Error(1), "error = \"amber\"".into()),
        (Page::Color, Id::Error(3), "error = \"magenta\"".into()),
        (Page::Color, Id::Commands(1), "commands = \"soft\"".into()),
        (Page::Color, Id::Commands(2), "commands = \"marked\"".into()),
        (Page::Color, Id::Commands(3), "commands = \"off\"".into()),
    ];
    for (page, id, line) in all {
        desk.app.show(page);
        assert!(!desk.app.enabled(Id::Reset), "before {id:?}");
        desk.click(id);
        assert_eq!(desk.file(), format!("{start}{line}\n"), "{id:?}");
        assert!(desk.app.enabled(Id::Reset), "{id:?} can go back");
        desk.app.key(Key::Undo, CTRL);
        assert_eq!(desk.file(), start, "{id:?} undone");
        // And with the button of the header.
        desk.app.show(page);
        desk.click(id);
        desk.click(Id::Reset);
        assert_eq!(desk.file(), start, "{id:?} back to nosh's own");
        desk.app.key(Key::Undo, CTRL);
        desk.app.key(Key::Undo, CTRL);
        assert_eq!(desk.file(), start);
    }
}

#[test]
fn what_is_chosen_already_changes_nothing() {
    let Some(mut desk) = Desk::new("") else {
        return;
    };
    for id in [Id::Layout(0), Id::Past(0), Id::Mark(0)] {
        assert!(desk.app.chosen(id));
        desk.click(id);
    }
    desk.app.show(Page::Color);
    for id in [Id::Theme(0), Id::Accent(0), Id::Mine(0), Id::Commands(0)] {
        assert!(desk.app.chosen(id));
        desk.click(id);
    }
    assert_eq!(desk.file(), "");
}

#[test]
fn any_accent_has_every_way_to_color_a_line() {
    let Some(mut desk) = Desk::new("accent = \"blue\"\n") else {
        return;
    };
    desk.app.show(Page::Color);
    assert!(desk.app.chosen(Id::Commands(0)));
    desk.click(Id::Commands(3));
    assert!(desk.file().contains("commands = \"off\""));
    desk.click(Id::Accent(4));
    assert!(desk.app.chosen(Id::Commands(3)));
}

#[test]
fn a_piece_is_taken_to_another_place() {
    let Some(mut desk) = Desk::new("") else {
        return;
    };
    let from = desk.app.layout.rect(Id::Piece(Piece::Result)).unwrap();
    let to = desk.app.layout.rect(Id::Piece(Piece::Git)).unwrap();
    let ((x, y), (tx, ty)) = (from.center(), to.center());
    desk.app.point(x, y);
    desk.app.press();
    desk.app.point(x + 2.0, y);
    assert!(desk.app.dragged().is_none(), "a hand that shakes");
    desk.app.point(tx, ty);
    assert_eq!(desk.app.dragged().map(|d| d.0), Some(Piece::Result));
    desk.app.release();
    assert!(
        desk.file().starts_with(
            "pieces = [\"machine\", \"dir\", \"git\", \"result\", \"vpn\", \"target\"]"
        )
    );
    // Let go out of the pieces, or with Escape, it goes back.
    let before = desk.file();
    let (x, y) = desk
        .app
        .layout
        .rect(Id::Piece(Piece::Vpn))
        .unwrap()
        .center();
    for escape in [false, true] {
        desk.app.point(x, y);
        desk.app.press();
        desk.app.point(900.0, 400.0);
        if escape {
            assert_eq!(desk.key(Key::Escape), Ask::Nothing);
        }
        desk.app.release();
        assert_eq!(desk.file(), before);
    }
}

#[test]
fn everything_can_be_done_with_the_keyboard() {
    let Some(mut desk) = Desk::new("") else {
        return;
    };
    // Tab goes through every group once and comes back.
    for page in [Page::Shape, Page::Color] {
        desk.app.show(page);
        desk.app.focus = None;
        let mut groups = Vec::new();
        loop {
            desk.key(Key::Tab);
            let group = desk.app.focus.unwrap().group();
            if groups.contains(&group) {
                break;
            }
            groups.push(group);
        }
        let mut there: Vec<_> = desk
            .app
            .layout
            .targets()
            .filter(|t| t.id != Id::Reset)
            .map(|t| t.id.group())
            .collect();
        there.dedup();
        for group in there {
            assert!(groups.contains(&group), "{group:?}");
        }
        // And the arrows, through every one of a group.
        for id in desk.app.layout.moving.clone().iter().map(|t| t.id) {
            if !id.stops() {
                continue;
            }
            let first = desk.app.layout.moving.iter();
            let mut first = first.map(|t| t.id).filter(|i| i.stops());
            let first = first.find(|i| i.group() == id.group());
            desk.app.focus = first;
            desk.app.focus_seen = true;
            for _ in 0..12 {
                if desk.app.focus == Some(id) {
                    break;
                }
                desk.key(Key::Right);
            }
            assert_eq!(desk.app.focus, Some(id));
        }
    }
    desk.app.show(Page::Shape);
    desk.app.focus = None;
    desk.app.focus_seen = false;
    desk.key(Key::Tab);
    desk.key(Key::Tab);
    assert_eq!(desk.app.focus, Some(Id::Layout(0)));
    desk.key(Key::Down);
    desk.key(Key::Down);
    desk.key(Key::Space);
    assert_eq!(desk.file(), "layout = \"above\"\n");
    desk.app.key(Key::Undo, CTRL);
    desk.app.focus = Some(Id::Piece(Piece::Result));
    desk.app.key(Key::Down, ALT);
    desk.app.key(Key::Right, ALT);
    assert_eq!(desk.app.focus, Some(Id::Piece(Piece::Result)));
    assert!(
        desk.file()
            .contains("[\"machine\", \"dir\", \"git\", \"result\"")
    );
    desk.app.key(Key::Left, ALT);
    desk.app.key(Key::Up, ALT);
    assert_eq!(desk.file(), "", "as it was");
    desk.app.key(Key::Tab, CTRL);
    assert_eq!(desk.app.page, Page::Color);
    assert_eq!(desk.key(Key::Escape), Ask::Close);
}

#[test]
fn a_file_changed_by_somebody_else_is_followed() {
    let Some(mut desk) = Desk::new("") else {
        return;
    };
    let path = desk.dir.join("nosh/config.toml");
    std::fs::write(&path, "layout = \"above\"\nmark = \"logo\"\n").unwrap();
    desk.app.reload();
    assert!(desk.app.chosen(Id::Layout(2)) && desk.app.chosen(Id::Mark(1)));
    std::fs::write(&path, "layout = \n").unwrap();
    desk.app.reload();
    assert!(desk.app.editor.trouble().is_some());
    desk.click(Id::Layout(1));
    assert_eq!(desk.file(), "layout = \n", "what is broken is not touched");
    assert!(desk.app.chosen(Id::Layout(2)));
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
        for page in [Page::Shape, Page::Color] {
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
            for page in [Page::Shape, Page::Color] {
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
        let tab = layout.rect(Id::Tab(Page::Shape)).unwrap();
        assert_eq!(at(tab.x + 20.0, tab.y + 6.0), accent);
        let other = layout.rect(Id::Tab(Page::Color)).unwrap();
        assert_eq!(at(other.x + 20.0, other.y + 6.0), pane);
        let chosen = layout.rect(Id::Layout(0)).unwrap();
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
