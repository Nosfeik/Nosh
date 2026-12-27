//! What the window knows and does, whatever draws it on the screen: pointer
//! and keys in, changes in the settings and a picture out.

use crate::canvas::Canvas;
use crate::fonts::Fonts;
use crate::layout::{self, CELL, Group, Id, Layout, Target};
use crate::look::Tones;
use crate::view::{self, Frame};
use nosh_config::section::{Piece, line, look, prompt};
use nosh_config::{Accent, Config, Depth, Mode, Palette, Store};
use nosh_preview::{ACCENTS, Editor, Page, Preview};
use nosh_prompt::Canvas as Space;
use std::collections::HashMap;
use tiny_skia::{Pixmap, PixmapMut};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    Tab,
    Escape,
    Space,
    Enter,
    Left,
    Right,
    Up,
    Down,
    /// The key that writes a z, wherever it is.
    Undo,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// What the window asks of whoever holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    Nothing,
    Close,
    /// The pointer took it by the header.
    Move,
}

/// What the pointer should look like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cursor {
    Arrow,
    Hand,
    Grabbing,
}

/// A press that has not been let go.
#[derive(Debug, Clone, Copy)]
struct Press {
    id: Id,
    from: (f32, f32),
    /// It is a piece, and it is on its way to another place.
    dragging: bool,
}

/// The pictures of terminals, until something in them changes.
pub type Pictures = HashMap<Shot, Pixmap>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shot {
    Main,
    Layout(usize),
    Commands(usize),
}

pub struct App {
    pub editor: Editor,
    store: Store,
    system: Option<Mode>,
    pub fonts: Fonts,
    pub logo: char,
    pub page: Page,
    pub size: (f32, f32),
    pub scale: f32,
    scroll: f32,
    pub pointer: Option<(f32, f32)>,
    press: Option<Press>,
    pub focus: Option<Id>,
    /// The mark is only seen while the keyboard is used.
    pub focus_seen: bool,
    pub layout: Layout,
    pub preview: Preview,
    pub tones: Tones,
    pub pictures: Pictures,
    /// Something changed since it was drawn.
    pub dirty: bool,
    /// The settings are others: their file may be new.
    pub wrote: bool,
}

/// How far a piece has to be taken to leave its place.
const DRAG: f32 = 6.0;

impl App {
    /// `system` is the theme of the terminal this was called from, when it
    /// is known.
    pub fn new(editor: Editor, store: Store, system: Option<Mode>, fonts: Fonts) -> Self {
        let mode = system.unwrap_or_else(|| store.system_mode());
        let config = editor.resolved(&store);
        let logo = nosh_preview::logo();
        let preview = preview(&config, mode, logo);
        let tones = Tones::new(&preview.theme.palette, mode);
        let mut app = Self {
            editor,
            store,
            system,
            fonts,
            logo,
            page: Page::default(),
            size: layout::SIZE,
            scale: 1.0,
            scroll: 0.0,
            pointer: None,
            press: None,
            focus: None,
            focus_seen: false,
            layout: Layout::default(),
            preview,
            tones,
            pictures: HashMap::new(),
            dirty: true,
            wrote: false,
        };
        app.arrange();
        app
    }

    pub fn config(&self) -> &Config {
        self.editor.config()
    }

    fn system_mode(&self) -> Mode {
        self.system.unwrap_or_else(|| self.store.system_mode())
    }

    /// The files that change what is seen here.
    pub fn watched(&self) -> Vec<std::path::PathBuf> {
        self.store.watched().map(Into::into).collect()
    }

    pub fn resize(&mut self, size: (f32, f32), scale: f32) {
        if (size, scale) == (self.size, self.scale) {
            return;
        }
        if scale != self.scale {
            self.fonts.clear();
        }
        (self.size, self.scale) = (size, scale);
        self.pictures.clear();
        self.arrange();
    }

    /// Something in the settings is another: everything is worked out again.
    fn refresh(&mut self) {
        self.wrote = true;
        let mode = self.system_mode();
        let config = self.editor.resolved(&self.store);
        self.preview = preview(&config, mode, self.logo);
        self.tones = Tones::new(&self.preview.theme.palette, mode);
        self.pictures.clear();
        self.arrange();
    }

    fn arrange(&mut self) {
        self.layout = layout::layout(&layout::Facts {
            size: self.size,
            page: self.page,
            order: self.editor.order().to_vec(),
            scroll: self.scroll,
        });
        self.scroll = self.layout.scroll;
        self.dirty = true;
    }

    // ------------------------------------------------------------ the files

    /// Some file changed.
    pub fn reload(&mut self) {
        let bar = self.store.reload();
        if self.editor.reload() || bar {
            self.refresh();
        }
    }

    // ------------------------------------------------------------ what is on

    /// Whether it is the chosen one of its group.
    pub fn chosen(&self, id: Id) -> bool {
        let config = self.config();
        match id {
            Id::Tab(page) => page == self.page,
            Id::Layout(n) => prompt::LAYOUT[n].1 == config.prompt.layout,
            Id::Past(n) => prompt::PAST[n].1 == config.prompt.past,
            Id::Mark(n) => prompt::MARK[n].1 == config.prompt.mark,
            Id::Spacing => config.prompt.spacing,
            Id::Piece(piece) => config.prompt.pieces.contains(&piece),
            Id::Theme(n) => THEMES[n] == config.look.theme,
            Id::Accent(n) => ACCENTS[n].0 == config.look.accent.name(),
            Id::Mine(n) => look::MINE[n].1 == config.look.mine,
            Id::Error(n) => look::ERROR[n].1 == config.look.error,
            Id::Commands(n) => line::COMMANDS[n].1 == config.line.commands,
            Id::Reset | Id::Close | Id::PieceBack(_) | Id::PieceForward(_) => false,
        }
    }

    pub fn enabled(&self, id: Id) -> bool {
        match id {
            Id::Reset => self.editor.changed(self.page),
            Id::PieceBack(piece) => self.editor.order().first() != Some(&piece),
            Id::PieceForward(piece) => self.editor.order().last() != Some(&piece),
            _ => true,
        }
    }

    /// The colors of a circle: what it would be with that choice.
    pub fn sample(&self, id: Id) -> nosh_config::Rgb {
        use nosh_config::{ErrorHue, Mine, Token};
        let mode = match self.preview.theme.palette.mode {
            Mode::Ansi => self.system_mode(),
            mode => mode,
        };
        let look = &self.preview.config.look;
        let (accent, mine, error, token) = match id {
            Id::Accent(0) => {
                let accent = self.editor.nosbar(&self.store);
                (accent, Mine::Auto, ErrorHue::Auto, Token::Accent)
            }
            Id::Accent(n) => {
                let accent = Accent::parse(ACCENTS[n].0).unwrap_or_default();
                (accent, Mine::Auto, ErrorHue::Auto, Token::Accent)
            }
            Id::Mine(n) => (look.accent, look::MINE[n].1, ErrorHue::Auto, Token::Mine),
            Id::Error(n) => (look.accent, Mine::Auto, look::ERROR[n].1, Token::Error),
            _ => (look.accent, Mine::Auto, ErrorHue::Auto, Token::Accent),
        };
        match Palette::new(mode, accent, mine, error).color(token) {
            nosh_config::Color::Rgb(rgb) => rgb,
            _ => self.tones.accent,
        }
    }

    // ------------------------------------------------------------ doing

    /// What pressing something does.
    fn activate(&mut self, id: Id) -> Ask {
        if !self.enabled(id) {
            return Ask::Nothing;
        }
        let editor = &mut self.editor;
        let changed = match id {
            Id::Close => return Ask::Close,
            Id::Tab(page) => {
                self.show(page);
                return Ask::Nothing;
            }
            Id::Reset => editor.reset(self.page),
            Id::Layout(n) => editor.choose(|c| c.prompt.layout = prompt::LAYOUT[n].1),
            Id::Piece(piece) => editor.toggle(piece),
            Id::PieceBack(piece) => editor.shift(piece, false),
            Id::PieceForward(piece) => editor.shift(piece, true),
            Id::Past(n) => editor.choose(|c| c.prompt.past = prompt::PAST[n].1),
            Id::Mark(n) => editor.choose(|c| c.prompt.mark = prompt::MARK[n].1),
            Id::Spacing => editor.choose(|c| c.prompt.spacing = !c.prompt.spacing),
            Id::Theme(n) => editor.choose(|c| c.look.theme = THEMES[n]),
            Id::Accent(n) => {
                let accent = Accent::parse(ACCENTS[n].0).unwrap_or_default();
                editor.choose(|c| c.look.accent = accent)
            }
            Id::Mine(n) => editor.choose(|c| c.look.mine = look::MINE[n].1),
            Id::Error(n) => editor.choose(|c| c.look.error = look::ERROR[n].1),
            Id::Commands(n) => {
                // The one that is lit already is what is wanted.
                if self.chosen(id) {
                    return Ask::Nothing;
                }
                let commands = line::COMMANDS[n].1;
                self.editor.choose(|c| c.line.commands = commands)
            }
        };
        if changed || self.editor.trouble().is_some() {
            self.refresh();
        }
        Ask::Nothing
    }

    pub fn show(&mut self, page: Page) {
        if page != self.page {
            self.page = page;
            self.scroll = 0.0;
            self.pictures.remove(&Shot::Main);
            self.arrange();
        }
    }

    fn undo(&mut self) {
        let before = self.config().clone();
        if !self.editor.undo() {
            return;
        }
        // What went back has to be seen.
        let after = self.config();
        if before.prompt != after.prompt {
            self.show(Page::Shape);
        } else if before != *after {
            self.show(Page::Color);
        }
        self.refresh();
    }

    // ------------------------------------------------------------ pointer

    pub fn hover(&self) -> Option<Id> {
        let (x, y) = self.pointer?;
        self.layout.at(x, y).filter(|id| self.enabled(*id))
    }

    /// The pointer is over the header, and not over its buttons.
    pub fn on_header(&self) -> bool {
        let (Some((x, y)), bottom) = (self.pointer, self.layout.header.bottom()) else {
            return false;
        };
        y < bottom && self.layout.at(x, y).is_none()
    }

    pub fn cursor(&self) -> Cursor {
        if self.press.is_some_and(|p| p.dragging) {
            Cursor::Grabbing
        } else if self.hover().is_some() {
            Cursor::Hand
        } else {
            Cursor::Arrow
        }
    }

    pub fn point(&mut self, x: f32, y: f32) {
        let before = self.hover();
        self.pointer = Some((x, y));
        if let Some(press) = &mut self.press {
            let far = (x - press.from.0).hypot(y - press.from.1) > DRAG;
            if far && matches!(press.id, Id::Piece(_)) {
                press.dragging = true;
            }
            self.dirty |= press.dragging;
        }
        self.dirty |= before != self.hover();
    }

    pub fn leave(&mut self) {
        self.dirty |= self.pointer.is_some();
        self.pointer = None;
        self.press = None;
    }

    pub fn press(&mut self) -> Ask {
        self.dirty |= self.focus_seen;
        self.focus_seen = false;
        let Some(from) = self.pointer else {
            return Ask::Nothing;
        };
        let header = self.on_header();
        match self.layout.at(from.0, from.1) {
            Some(id) => {
                self.press = Some(Press {
                    id,
                    from,
                    dragging: false,
                });
                if id.stops() {
                    self.focus = Some(id);
                }
                Ask::Nothing
            }
            // Up to the top: a hand that takes a window aims there.
            None if header => Ask::Move,
            None => Ask::Nothing,
        }
    }

    pub fn release(&mut self) -> Ask {
        let Some(press) = self.press.take() else {
            return Ask::Nothing;
        };
        self.dirty = true;
        let Some((x, y)) = self.pointer else {
            return Ask::Nothing;
        };
        if let (true, Id::Piece(piece)) = (press.dragging, press.id) {
            if let Some(to) = self.slot(x, y)
                && self.editor.place(piece, to)
            {
                self.refresh();
            }
            return Ask::Nothing;
        }
        if self.layout.at(x, y) == Some(press.id) {
            self.activate(press.id)
        } else {
            Ask::Nothing
        }
    }

    /// The piece on its way, and where the pointer took it.
    pub fn dragged(&self) -> Option<(Piece, (f32, f32))> {
        match (self.press, self.pointer) {
            (
                Some(Press {
                    id: Id::Piece(piece),
                    from,
                    dragging: true,
                }),
                Some((x, y)),
            ) => Some((piece, (x - from.0, y - from.1))),
            _ => None,
        }
    }

    /// The place among the pieces that is under a point.
    pub fn slot(&self, x: f32, y: f32) -> Option<usize> {
        self.editor.order().iter().position(|piece| {
            let whole = self.piece(*piece);
            whole.is_some_and(|r| r.inset(-3.0).holds(x, y))
        })
    }

    /// The whole card of a piece, with its arrows.
    pub fn piece(&self, piece: Piece) -> Option<crate::canvas::Rect> {
        let back = self.layout.rect(Id::PieceBack(piece))?;
        let forward = self.layout.rect(Id::PieceForward(piece))?;
        Some(crate::canvas::Rect {
            w: forward.right() - back.x,
            ..back
        })
    }

    /// The wheel, in logical pixels.
    pub fn wheel(&mut self, by: f32) {
        let Some((x, y)) = self.pointer else { return };
        if let Some(Id::Tab(_)) = self.layout.at(x, y) {
            self.show(if by > 0.0 { Page::Color } else { Page::Shape });
            return;
        }
        let to = (self.scroll + by).clamp(0.0, self.layout.reach);
        if to != self.scroll && self.layout.viewport.holds(x, y) {
            self.scroll = to;
            self.arrange();
        }
    }

    // ------------------------------------------------------------ keys

    pub fn key(&mut self, key: Key, mods: Mods) -> Ask {
        match key {
            Key::Escape if self.press.is_some_and(|p| p.dragging) => {
                self.press = None;
                self.dirty = true;
            }
            Key::Escape => return Ask::Close,
            Key::Undo if mods.ctrl => self.undo(),
            Key::Undo => {}
            Key::Tab if mods.ctrl => {
                let other = match self.page {
                    Page::Shape => Page::Color,
                    Page::Color => Page::Shape,
                };
                self.show(other);
                let on_page = self.focus.is_some_and(|id| self.layout.rect(id).is_some());
                if !on_page {
                    self.focus = self.focus.map(|_| Id::Tab(other));
                }
            }
            Key::Tab => self.next_group(mods.shift),
            Key::Space | Key::Enter => {
                if !self.focus_seen {
                    self.look_at(self.focus.unwrap_or(Id::Tab(self.page)));
                    return Ask::Nothing;
                }
                if let Some(id) = self.focus {
                    return self.activate(id);
                }
            }
            Key::Left | Key::Right | Key::Up | Key::Down => {
                if let (true, Some(Id::Piece(piece))) = (mods.alt, self.focus) {
                    self.move_piece(piece, key);
                } else {
                    self.arrow(key);
                }
            }
        }
        Ask::Nothing
    }

    /// Puts the mark of the keyboard somewhere, where it can be seen.
    fn look_at(&mut self, id: Id) {
        self.focus = Some(id);
        self.focus_seen = true;
        let to = self.layout.scroll_to(id);
        if to != self.scroll {
            self.scroll = to;
            self.arrange();
        }
        self.dirty = true;
    }

    /// The controls first, and the two buttons of the header at the end.
    fn stops(&self) -> Vec<Target> {
        let (buttons, tabs) = self.layout.fixed.split_at(2);
        let all = tabs.iter().chain(&self.layout.moving).chain(buttons);
        all.filter(|t| t.id.stops() && self.enabled(t.id))
            .copied()
            .collect()
    }

    fn next_group(&mut self, back: bool) {
        let stops = self.stops();
        let mut groups: Vec<Group> = stops.iter().map(|t| t.id.group()).collect();
        groups.dedup();
        let now = self.focus.filter(|_| self.focus_seen).map(Id::group);
        let at = now.and_then(|g| groups.iter().position(|o| *o == g));
        let count = groups.len();
        let next = match at {
            Some(at) if back => (at + count - 1) % count,
            Some(at) => (at + 1) % count,
            None if back => count - 1,
            None => 0,
        };
        let mut inside = stops.iter().filter(|t| t.id.group() == groups[next]);
        let first = inside.clone().next().map(|t| t.id);
        // Of a group where one is chosen, that one.
        let radio = groups[next] != Group::Pieces;
        let chosen = inside.find(|t| radio && self.chosen(t.id)).map(|t| t.id);
        if let Some(id) = chosen.or(first) {
            self.look_at(id);
        }
    }

    /// To the closest one of the same group in that direction.
    fn arrow(&mut self, key: Key) {
        let Some(now) = self.focus.filter(|_| self.focus_seen) else {
            self.look_at(self.focus.unwrap_or(Id::Tab(self.page)));
            return;
        };
        let stops = self.stops();
        let group: Vec<&Target> = stops
            .iter()
            .filter(|t| t.id.group() == now.group())
            .collect();
        let Some(at) = group.iter().position(|t| t.id == now) else {
            return;
        };
        let (x, y) = group[at].rect.center();
        let ahead = |t: &&&Target| {
            let (tx, ty) = t.rect.center();
            let (dx, dy) = (tx - x, ty - y);
            match key {
                Key::Left => dx < -1.0 && dy.abs() < CELL / 2.0,
                Key::Right => dx > 1.0 && dy.abs() < CELL / 2.0,
                Key::Up => dy < -1.0,
                _ => dy > 1.0,
            }
        };
        let far = |t: &Target| {
            let (tx, ty) = t.rect.center();
            // Straight on before sideways.
            let (dx, dy) = ((tx - x).abs(), (ty - y).abs());
            match key {
                Key::Left | Key::Right => dx + 4.0 * dy,
                _ => dy * 4.0 + dx,
            }
        };
        let closest = group
            .iter()
            .filter(ahead)
            .min_by(|a, b| far(a).total_cmp(&far(b)))
            .map(|t| t.id);
        // At the end of a row, the next one.
        let next = closest.or_else(|| match key {
            Key::Left => at.checked_sub(1).map(|n| group[n].id),
            Key::Right => group.get(at + 1).map(|t| t.id),
            _ => None,
        });
        if let Some(id) = next {
            self.look_at(id);
        }
    }

    fn move_piece(&mut self, piece: Piece, key: Key) {
        let Some(at) = self.editor.order().iter().position(|p| *p == piece) else {
            return;
        };
        let to = match key {
            Key::Left => at.checked_sub(1),
            Key::Right => Some(at + 1),
            Key::Up => at.checked_sub(2),
            _ => Some(at + 2),
        };
        if let Some(to) = to.filter(|t| *t < self.editor.order().len())
            && self.editor.place(piece, to)
        {
            self.refresh();
            self.look_at(Id::Piece(piece));
        }
    }

    // ------------------------------------------------------------ drawing

    /// Draws the window whole in a buffer of `wide` pixels a row, blue first.
    /// `origin` is where it starts in it: nothing around it is touched.
    pub fn draw(&mut self, pixels: &mut [u8], wide: u32, origin: (i32, i32), frame: Frame) {
        let tall = (self.size.1 * self.scale).round() as u32;
        let row = wide as usize * 4;
        // Only its own rows: the cards move, and there is more of them than
        // window.
        let from = origin.1 as usize * row;
        let rows = pixels.get_mut(from..from + tall as usize * row);
        let map = rows.and_then(|rows| PixmapMut::from_bytes(rows, wide, tall));
        if let Some(map) = map {
            let mut canvas = Canvas {
                map,
                scale: self.scale,
                origin: (origin.0, 0),
            };
            view::draw(self, &mut canvas, frame);
        }
        self.dirty = false;
    }
}

fn preview(config: &Config, mode: Mode, logo: char) -> Preview {
    let space = Space {
        logo,
        ..Space::default()
    };
    Preview::new(config, mode, Depth::True, space)
}

/// `theme = `, in the order they are offered.
pub const THEMES: [Option<Mode>; 3] = [None, Some(Mode::Dark), Some(Mode::Light)];

const _: () = {
    // The layout has a place for each of these.
    assert!(prompt::LAYOUT.len() == 4 && prompt::PAST.len() == 4 && prompt::MARK.len() == 3);
    assert!(look::MINE.len() == 5 && look::ERROR.len() == 4 && line::COMMANDS.len() == 4);
};
