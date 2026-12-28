//! The window on a desk: used as a person would, without a screen.

#![allow(dead_code, clippy::unwrap_used, clippy::panic)]

use nosh_config::section::Piece;
use nosh_config::{File, Mode, Store};
use nosh_preview::{Editor, menu};
use nosh_window::fonts::Fonts;
use nosh_window::layout::{Id, Look, PLACES, Place};
use nosh_window::{App, Key, Mods, Reply, still};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};

pub struct Desk {
    pub dir: PathBuf,
    pub app: App,
    pub now: f64,
}

impl Drop for Desk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

pub const PLAIN: Mods = Mods {
    shift: false,
    ctrl: false,
    alt: false,
};
pub const CTRL: Mods = Mods {
    ctrl: true,
    ..PLAIN
};
pub const SHIFT: Mods = Mods {
    shift: true,
    ..PLAIN
};
pub const UNDO: Key = Key::Letter('z');

/// Almost nothing: the folder and the sign.
pub const LEAST_PROMPT: &str = "left = [\"dir\"]\nright = []\npieces = [\"dir\"]\n";
/// One with a bit of everything, as somebody would have it.
pub const FULL: &str = "\
mark = \"logo\"
accent = \"blue\"
pieces = [\"result\", \"machine\", \"dir\", \"git\", \"vpn\", \"target\"]
left = [\"machine\", \"dir\", \"vpn\", \"git\"]
right = [\"result\", \"target\"]
";

impl Desk {
    /// `None` on a machine without fonts.
    pub fn new(text: &str) -> Option<Self> {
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
        Some(Self { dir, app, now: 0.0 })
    }

    pub fn file(&self) -> String {
        std::fs::read_to_string(self.dir.join("nosh/config.toml")).unwrap()
    }

    pub fn sides(&self) -> [Vec<Piece>; 4] {
        menu::sides(self.app.config())
    }

    /// Time goes by, with a picture of each frame of it.
    pub fn wait(&mut self, seconds: f64) {
        for _ in 0..(seconds * 60.0).ceil() as usize {
            self.now += 1.0 / 60.0;
            self.app.tick(self.now);
            still::still(&mut self.app);
        }
    }

    pub fn center(&mut self, id: Id) -> (f32, f32) {
        let layout = &self.app.layout;
        let pop = layout
            .target(id)
            .is_some_and(|t| t.layer == nosh_window::layout::Layer::Pop);
        let now = if pop {
            layout.pop_scroll
        } else {
            layout.scroll
        };
        let by = layout.scroll_to(id) - now;
        if by != 0.0 {
            if let Some(view) = layout.pop.filter(|_| pop) {
                let (x, y) = view.center();
                self.app.point(x, y);
            }
            self.app.wheel(by);
        }
        let rect = self.app.layout.rect(id);
        rect.unwrap_or_else(|| panic!("{id:?} is not there"))
            .center()
    }

    /// Goes to where it is, as a person would, and presses it.
    pub fn click(&mut self, id: Id) -> Reply {
        let (x, y) = self.center(id);
        self.app.point(x, y);
        assert_eq!(self.app.hover(), Some(id));
        assert_eq!(self.app.press(), Reply::Nothing);
        let reply = self.app.release();
        self.app.leave();
        reply
    }

    /// Takes something to a point without opening the hand.
    pub fn take(&mut self, id: Id, to: (f32, f32)) {
        let (x, y) = self.center(id);
        self.app.point(x, y);
        self.app.press();
        self.app.point(x + 2.0, y);
        assert!(self.app.drag.is_none(), "a hand that shakes");
        self.app.point(to.0, to.1);
        assert!(self.app.drag.is_some());
    }

    pub fn drag(&mut self, id: Id, to: (f32, f32)) {
        self.take(id, to);
        self.app.release();
        self.app.leave();
    }

    /// The answer of something to choose, by its key and its value.
    pub fn answer(&self, key: &str, value: &str) -> Id {
        let all = self.app.controls.iter().enumerate();
        let mut mine = all.filter(|(_, c)| c.ask.key == key);
        let found = mine.find_map(|(n, control)| {
            let mut answers = control.ask.answers().iter();
            let at = answers.position(|a| a.value.as_deref() == Some(value))?;
            Some(Id::Choice(n, at))
        });
        found.unwrap_or_else(|| panic!("{key} = {value} is not there"))
    }

    pub fn field(&self, key: &str) -> Id {
        let mut all = self.app.controls.iter();
        let at = all.position(|c| c.ask.key == key && c.look == Look::Field);
        Id::Field(at.unwrap_or_else(|| panic!("{key} has no field")))
    }

    pub fn switch(&self, key: &str) -> Id {
        let mut all = self.app.controls.iter();
        let at = all.position(|c| c.ask.key == key);
        Id::Switch(at.unwrap_or_else(|| panic!("{key} is not there")))
    }

    /// Time goes by, and nobody draws it.
    pub fn later(&mut self, seconds: f64) {
        self.now += seconds;
        self.app.tick(self.now);
    }

    /// The letters of the terminal with their colors.
    pub fn terminal(&self) -> String {
        let mut segs: Vec<_> = self.app.stage.segs.iter().collect();
        segs.sort_by_key(|s| (s.y, s.x));
        let cells = segs.iter().flat_map(|s| s.cells.iter());
        cells
            .map(|g| format!("{}{:?}{:?}", g.c, g.fg, g.bg))
            .chain(segs.iter().map(|s| format!("{},{}", s.x, s.y)))
            .collect()
    }

    pub fn wanted(&self) -> Vec<Piece> {
        self.app.config().prompt.wanted()
    }

    /// Presses and lets go where the pointer is.
    pub fn press(&mut self) {
        self.app.press();
        self.app.release();
    }

    /// Goes through every place, and each of the tools, with its detail.
    pub fn places(&mut self, mut look: impl FnMut(&mut Self, &str)) {
        for place in PLACES {
            let count = if place == Place::Tools { 2 } else { 1 };
            for tool in 0..count {
                self.app.show(place);
                self.app.take_up(tool);
                if self.app.layout.rect(Id::More).is_some() && !self.app.more {
                    self.click(Id::More);
                }
                look(self, &format!("{place:?} {tool}"));
            }
        }
    }

    pub fn key(&mut self, key: Key) -> Reply {
        self.app.key(key, PLAIN)
    }

    pub fn write(&mut self, text: &str) {
        for c in text.chars() {
            self.key(Key::Letter(c));
        }
    }
}
