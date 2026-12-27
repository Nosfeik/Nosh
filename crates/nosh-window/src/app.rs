//! What the window knows and does, whatever draws it on the screen: pointer
//! and keys in, changes in the settings and a picture out.

use crate::canvas::{Canvas, Rect};
use crate::fonts::Fonts;
use crate::layout::{self, CELL, Card, Id, Layout, Sheet, Takes, Target};
use crate::look::Tones;
use crate::view::{self, Frame};
use nosh_config::describe::{Part, SIDES, Shown};
use nosh_config::section::Piece;
use nosh_config::{Accent, Config, Depth, Mode, Store};
use nosh_preview::menu::{self, in_ours};
use nosh_preview::{Ask, Editor, Preview, What};
use nosh_prompt::piece::Group;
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
    Backspace,
    Delete,
    /// What the key writes, wherever it is in the keyboard.
    Letter(char),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

/// What the window asks of whoever holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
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
    Choice(usize, usize),
    /// In no more than so many columns.
    Piece(Piece, i32),
}

pub struct App {
    pub editor: Editor,
    store: Store,
    system: Option<Mode>,
    pub fonts: Fonts,
    pub part: Part,
    /// The piece whose own things are open.
    pub open: Option<Piece>,
    /// The detail of the part is seen.
    pub more: bool,
    pub search: String,
    /// The group of pieces that is seen, among [`menu::groups`].
    pub group: usize,
    /// What is being written in a field, until Enter.
    pub draft: Option<(usize, String)>,
    pub size: (f32, f32),
    pub scale: f32,
    scroll: f32,
    pub pointer: Option<(f32, f32)>,
    press: Option<Press>,
    pub focus: Option<Id>,
    /// The mark is only seen while the keyboard is used.
    pub focus_seen: bool,
    pub layout: Layout,
    /// With the settings of the file.
    pub preview: Preview,
    /// What the terminal shows when it is not that: the settings with what is
    /// under the pointer.
    trial: Option<(Id, Config)>,
    /// The last thing to choose that was pointed at: each tool is seen while
    /// it is of it.
    pub about: Option<usize>,
    pub tones: Tones,
    /// What there is to choose now, the ones of the detail at the end.
    pub asks: Vec<Ask>,
    first: usize,
    cards: Vec<Card>,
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
        let preview = Preview::new(&config, mode, Depth::True, nosh_preview::canvas());
        let tones = Tones::new(&preview.theme.palette, mode);
        let mut app = Self {
            editor,
            store,
            system,
            fonts,
            part: Part::Shape,
            open: None,
            more: false,
            search: String::new(),
            group: 0,
            draft: None,
            size: layout::SIZE,
            scale: 1.0,
            scroll: 0.0,
            pointer: None,
            press: None,
            focus: None,
            focus_seen: false,
            layout: Layout::default(),
            preview,
            trial: None,
            about: None,
            tones,
            asks: Vec::new(),
            first: 0,
            cards: Vec::new(),
            pictures: HashMap::new(),
            dirty: true,
            wrote: false,
        };
        app.ask();
        app
    }

    pub fn config(&self) -> &Config {
        self.editor.config()
    }

    pub fn system_mode(&self) -> Mode {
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
        self.preview = Preview::new(&config, mode, Depth::True, self.preview.canvas);
        self.tones = Tones::new(&self.preview.theme.palette, mode);
        self.ask();
    }

    /// Works out what there is to choose in the part that is open.
    fn ask(&mut self) {
        let asks = match (self.part, self.open) {
            (Part::Pieces, Some(piece)) => menu::piece_asks(self.config(), piece),
            (Part::Pieces, None) => Vec::new(),
            (part, _) => menu::asks(self.config(), part),
        };
        let (mut asks, detail): (Vec<Ask>, Vec<Ask>) =
            self.preview.worth(asks).into_iter().partition(|a| a.first);
        self.first = asks.len();
        asks.extend(detail);
        let own = menu::part_title(self.part);
        let card = |ask: &Ask| Card {
            title: (ask.title != own).then_some(ask.title),
            shown: ask.shown,
            takes: match &ask.takes {
                What::Answers(all) => {
                    let rows = match ask.shown {
                        Shown::Piece => 1,
                        // The same in any width.
                        Shown::Tool => self.preview.wide(100).enough(ask),
                        _ => self.preview.wide(34).enough(ask),
                    };
                    Takes::Answers(all.len(), rows)
                }
                What::Number(..) => Takes::Number,
                What::Text(_) => Takes::Text,
            },
        };
        self.cards = asks.iter().map(card).collect();
        self.asks = asks;
        self.trial = None;
        self.pictures.clear();
        self.arrange();
        self.try_out();
    }

    /// The rows the drawings of something to choose have.
    pub fn tall(&self, ask: usize) -> usize {
        match self.cards.get(ask).map(|c| c.takes) {
            Some(Takes::Answers(_, rows)) => rows,
            _ => 0,
        }
    }

    /// The preview as it would be with an answer: with nosbar's own accent, if
    /// that is the one.
    pub fn with_answer(&self, ask: &Ask, at: usize) -> Preview {
        self.with(&ask.answer(self.config(), at))
    }

    fn with(&self, config: &Config) -> Preview {
        let mut config = config.clone();
        if config.look.accent == Accent::Nosbar {
            config.look.accent = self.editor.nosbar(&self.store);
        }
        self.preview.of(&config)
    }

    /// What the terminal shows now.
    pub fn seen(&self) -> Preview {
        match &self.trial {
            Some((_, config)) => self.with(config),
            None => self.preview.of(&self.preview.config),
        }
    }

    fn arrange(&mut self) {
        let sheet = match (self.part, self.open) {
            (Part::Pieces, Some(piece)) => Sheet::Piece {
                piece,
                sides: menu::has_sides(self.config()),
                title: in_ours(["Lado", "Side"]),
                asks: self.cards.clone(),
            },
            (Part::Pieces, None) => {
                let count = menu::has_sides(self.config());
                let sides = menu::sides(self.config());
                Sheet::Pieces {
                    sides: sides.into_iter().take(count).collect(),
                    titles: SIDES.iter().take(count).map(|s| in_ours(s.1)).collect(),
                    groups: menu::groups().count(),
                    spare: self.spare(),
                }
            }
            _ => Sheet::Asks {
                asks: self.cards.clone(),
                more: (self.first < self.asks.len()).then_some(self.more),
                first: self.first,
            },
        };
        self.layout = layout::layout(&layout::Facts {
            size: self.size,
            parts: menu::parts().collect(),
            sheet,
            scroll: self.scroll,
        });
        self.scroll = self.layout.scroll;
        self.dirty = true;
    }

    fn spare(&self) -> Vec<Piece> {
        let group: Option<Group> = menu::groups().nth(self.group).map(|g| g.0);
        menu::spare(self.config(), group, &self.search)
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
        match id {
            Id::Part(part) => part == self.part,
            Id::Choice(ask, at) => self.asks.get(ask).is_some_and(|a| a.now == Some(at)),
            Id::Group(n) => n == self.group && self.search.is_empty(),
            Id::Side(n) => self
                .open
                .is_some_and(|p| menu::sides(self.config())[n].contains(&p)),
            _ => false,
        }
    }

    pub fn enabled(&self, id: Id) -> bool {
        let place = |piece: Piece| {
            let sides = menu::sides(self.config());
            let side = sides.iter().find(|s| s.contains(&piece));
            side.and_then(|s| Some((s.iter().position(|p| *p == piece)?, s.len())))
        };
        match id {
            Id::Undo => self.editor.can_undo(),
            Id::Reset => match self.open {
                Some(piece) => self.config().prompt.of(piece).is_some(),
                None => self.editor.changed(self.part),
            },
            Id::Raise(piece) => place(piece).is_some_and(|(at, _)| at > 0),
            Id::Lower(piece) => place(piece).is_some_and(|(at, all)| at + 1 < all),
            Id::Less(n) => self.number(n).is_some_and(|(now, _)| now > 0),
            Id::Bigger(n) => self.number(n).is_some_and(|(now, most)| now < most),
            _ => true,
        }
    }

    pub fn number(&self, ask: usize) -> Option<(u32, u32)> {
        match self.asks.get(ask)?.takes {
            What::Number(now, most) => Some((now, most)),
            _ => None,
        }
    }

    // ------------------------------------------------------------ doing

    /// The settings with something done, for what changes them.
    fn done(&self, id: Id) -> Option<Config> {
        let config = self.config();
        let new = match id {
            Id::Choice(ask, at) => self.asks.get(ask)?.answer(config, at),
            Id::Add(piece) => menu::put(config, piece, Some(menu::home(config, piece))),
            Id::Out(piece) => menu::put(config, piece, None),
            Id::Side(side) => {
                let piece = self.open?;
                let sides = menu::sides(config);
                if sides[side].contains(&piece) {
                    return None;
                }
                menu::put(config, piece, Some((side, usize::MAX)))
            }
            Id::Raise(piece) | Id::Lower(piece) => {
                let sides = menu::sides(config);
                let side = sides.iter().position(|s| s.contains(&piece))?;
                let at = sides[side].iter().position(|p| *p == piece)?;
                let to = if id == Id::Raise(piece) {
                    at.checked_sub(1)?
                } else {
                    at + 1
                };
                menu::put(config, piece, Some((side, to)))
            }
            Id::Less(n) | Id::Bigger(n) => {
                let (now, most) = self.number(n)?;
                let to = if id == Id::Less(n) {
                    now.saturating_sub(1)
                } else {
                    (now + 1).min(most)
                };
                self.asks.get(n)?.write(config, &to.to_string())
            }
            _ => return None,
        };
        (new != *config).then_some(new)
    }

    /// Shows in the terminal what is under the pointer or under the mark of the
    /// keyboard, as if it was chosen.
    fn try_out(&mut self) {
        let held = self.press.is_some_and(|p| p.dragging);
        let id = self.hover().or(self.focus.filter(|_| self.focus_seen));
        let id = id.filter(|id| !held && matches!(id, Id::Choice(..) | Id::Add(_) | Id::Side(_)));
        if let (Part::Tools, Some(Id::Choice(ask, _))) = (self.part, id)
            && self.about.replace(ask) != Some(ask)
        {
            self.pictures.remove(&Shot::Main);
            self.dirty = true;
        }
        if id == self.trial.as_ref().map(|t| t.0) {
            return;
        }
        let had = self.trial.is_some();
        self.trial = id.and_then(|id| Some((id, self.done(id)?)));
        if had || self.trial.is_some() {
            self.pictures.remove(&Shot::Main);
            self.dirty = true;
        }
    }

    /// What pressing something does.
    fn activate(&mut self, id: Id) -> Reply {
        if !self.enabled(id) {
            return Reply::Nothing;
        }
        match id {
            Id::Close => return Reply::Close,
            Id::Undo => self.undo(),
            Id::Part(part) => self.show(part),
            Id::More => {
                self.more = !self.more;
                if !self.more {
                    self.scroll = 0.0;
                }
                self.arrange();
            }
            Id::Group(n) => self.look_in(n),
            Id::Piece(piece) => self.enter(Some(piece)),
            Id::Back => self.leave_piece(),
            Id::Search => self.dirty = true,
            Id::Field(n) => {
                let now = self.asks.get(n).map(|a| &a.takes);
                if let Some(What::Text(now)) = now {
                    self.draft = Some((n, now.clone()));
                }
                self.dirty = true;
            }
            Id::Reset => {
                let changed = match self.open {
                    Some(piece) => self.editor.choose(|c| {
                        c.prompt.own.remove(&piece);
                    }),
                    None => self.editor.reset(self.part),
                };
                self.changed(changed);
            }
            _ => {
                let Some(new) = self.done(id) else {
                    return Reply::Nothing;
                };
                self.take(new);
                if let (Id::Out(piece), Some(open)) = (id, self.open)
                    && piece == open
                {
                    self.enter(None);
                }
            }
        }
        Reply::Nothing
    }

    fn take(&mut self, new: Config) {
        let changed = self.editor.choose(|config| *config = new);
        self.changed(changed);
    }

    fn changed(&mut self, changed: bool) {
        if changed || self.editor.trouble().is_some() {
            self.refresh();
        }
        // The one that was pressed may not be there any more.
        if self.focus.is_some_and(|id| self.layout.rect(id).is_none()) {
            self.focus = None;
        }
    }

    pub fn show(&mut self, part: Part) {
        if part != self.part || self.open.is_some() {
            self.part = part;
            self.more = false;
            self.about = None;
            // The first group with something to put in.
            let some = |g: &(Group, &str)| !menu::spare(self.config(), Some(g.0), "").is_empty();
            self.group = menu::groups().position(|g| some(&g)).unwrap_or(0);
            self.search.clear();
            self.enter(None);
        }
    }

    /// Shows the pieces of a group.
    pub fn look_in(&mut self, group: usize) {
        self.group = group;
        self.search.clear();
        self.arrange();
    }

    /// Opens what a piece has to choose, or goes back to the lists.
    pub fn enter(&mut self, piece: Option<Piece>) {
        self.open = piece;
        self.scroll = 0.0;
        self.draft = None;
        self.ask();
        if self.focus.is_some_and(|id| self.layout.rect(id).is_none()) {
            self.focus = None;
        }
    }

    fn leave_piece(&mut self) {
        let piece = self.open;
        self.enter(None);
        // Back where one was.
        self.focus = piece
            .map(Id::Piece)
            .filter(|id| self.layout.rect(*id).is_some());
        if let Some(id) = self.focus {
            self.scroll = self.layout.scroll_to(id);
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
        let same = |part: Part| {
            let all = menu::asks(&before, part);
            let pieces = |c: &Config| (c.prompt.pieces.clone(), c.prompt.lists.clone());
            all == menu::asks(after, part)
                && (part != Part::Pieces
                    || (pieces(&before) == pieces(after) && before.prompt.own == after.prompt.own))
        };
        let part = menu::parts().find(|p| !same(*p));
        self.refresh();
        if let Some(part) = part.filter(|p| *p != self.part) {
            self.show(part);
        }
        self.changed(false);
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
            if far && matches!(press.id, Id::Piece(_) | Id::Add(_)) {
                press.dragging = true;
            }
            self.dirty |= press.dragging;
        }
        self.dirty |= before != self.hover();
        self.try_out();
    }

    pub fn leave(&mut self) {
        self.dirty |= self.pointer.is_some();
        self.pointer = None;
        self.press = None;
        self.try_out();
    }

    pub fn press(&mut self) -> Reply {
        self.dirty |= self.focus_seen;
        self.focus_seen = false;
        let Some(from) = self.pointer else {
            return Reply::Nothing;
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
                self.finish_field(id);
                Reply::Nothing
            }
            // Up to the top: a hand that takes a window aims there.
            None if header => Reply::Move,
            None => Reply::Nothing,
        }
    }

    pub fn release(&mut self) -> Reply {
        let Some(press) = self.press.take() else {
            return Reply::Nothing;
        };
        self.dirty = true;
        let Some((x, y)) = self.pointer else {
            return Reply::Nothing;
        };
        if let (true, Id::Piece(piece) | Id::Add(piece)) = (press.dragging, press.id) {
            // Out of the lists, a piece that was in goes out.
            let to = self.layout.slot(piece, x, y);
            let away = matches!(press.id, Id::Piece(_)) && self.over_spare(x, y);
            if to.is_some() || away {
                let new = menu::put(self.config(), piece, to);
                self.take(new);
            }
            self.try_out();
            return Reply::Nothing;
        }
        let same = self.layout.at(x, y) == Some(press.id);
        let reply = if same {
            self.activate(press.id)
        } else {
            Reply::Nothing
        };
        self.try_out();
        reply
    }

    /// Over the pieces that are out: the card after the lists.
    pub fn over_spare(&self, x: f32, y: f32) -> bool {
        let card = self.layout.cards.get(self.layout.lists.len());
        !self.layout.lists.is_empty()
            && self.layout.viewport.holds(x, y)
            && card.is_some_and(|c| c.holds(x, y))
    }

    /// The piece on its way, and where the pointer took its row.
    pub fn dragged(&self) -> Option<(Piece, Rect)> {
        let press = self.press.filter(|p| p.dragging)?;
        let (x, y) = self.pointer?;
        let (Id::Piece(piece) | Id::Add(piece)) = press.id else {
            return None;
        };
        let rect = match press.id {
            Id::Piece(piece) => self.layout.piece(piece)?,
            id => self.layout.rect(id)?,
        };
        Some((piece, rect.moved(x - press.from.0, y - press.from.1)))
    }

    /// The wheel, in logical pixels.
    pub fn wheel(&mut self, by: f32) {
        let to = (self.scroll + by).clamp(0.0, self.layout.reach);
        if to != self.scroll {
            self.scroll = to;
            self.arrange();
            self.try_out();
        }
    }

    // ------------------------------------------------------------ keys

    pub fn key(&mut self, key: Key, mods: Mods) -> Reply {
        let reply = self.pressed(key, mods);
        self.try_out();
        reply
    }

    fn pressed(&mut self, key: Key, mods: Mods) -> Reply {
        if mods.ctrl {
            match key {
                Key::Letter('z' | 'Z') => self.undo(),
                Key::Tab => self.next_part(mods.shift),
                _ => {}
            }
            return Reply::Nothing;
        }
        if self.write(key, mods) {
            self.dirty = true;
            return Reply::Nothing;
        }
        match key {
            Key::Escape if self.press.is_some_and(|p| p.dragging) => {
                self.press = None;
                self.dirty = true;
            }
            Key::Escape if self.open.is_some() => self.leave_piece(),
            Key::Escape => return Reply::Close,
            Key::Tab => self.next_group(mods.shift),
            Key::Space | Key::Enter => {
                if !self.focus_seen {
                    self.look_at(self.focus.unwrap_or(Id::Part(self.part)));
                    return Reply::Nothing;
                }
                if let Some(id) = self.focus {
                    return self.activate(id);
                }
            }
            Key::Backspace | Key::Delete => {
                if let (Some(Id::Piece(piece)), true) = (self.focus, self.focus_seen) {
                    let next = self.beside(piece);
                    self.activate(Id::Out(piece));
                    if let Some(next) = next {
                        self.look_at(Id::Piece(next));
                    }
                } else if self.open.is_some() {
                    self.leave_piece();
                }
            }
            Key::Left | Key::Right | Key::Up | Key::Down => {
                if let (true, Some(Id::Piece(piece))) = (mods.alt, self.focus) {
                    self.move_piece(piece, key);
                } else {
                    self.arrow(key);
                }
            }
            Key::Letter(_) => {}
        }
        Reply::Nothing
    }

    /// The keys that write, where something is being written. In the pieces any
    /// letter starts looking for one.
    fn write(&mut self, key: Key, mods: Mods) -> bool {
        if mods.alt {
            return false;
        }
        if let Some((_, text)) = &mut self.draft {
            match key {
                Key::Letter(c) => text.push(c),
                Key::Space => text.push(' '),
                Key::Backspace => {
                    text.pop();
                }
                Key::Escape => self.draft = None,
                Key::Enter => self.finish_field(Id::Close),
                _ => {
                    self.finish_field(Id::Close);
                    return false;
                }
            }
            return true;
        }
        if self.part != Part::Pieces || self.open.is_some() {
            return false;
        }
        let here = self.focus == Some(Id::Search);
        match key {
            Key::Letter(c) => self.search.push(c),
            Key::Space if here && !self.search.is_empty() => self.search.push(' '),
            Key::Backspace if here => {
                self.search.pop();
            }
            Key::Escape if !self.search.is_empty() => self.search.clear(),
            // To the first one that was found.
            Key::Enter if here => {
                if let Some(first) = self.spare().first() {
                    self.look_at(Id::Add(*first));
                }
                return true;
            }
            _ => return false,
        }
        self.arrange();
        self.look_at(Id::Search);
        true
    }

    /// What was written in a field is taken, unless one is still in it.
    fn finish_field(&mut self, to: Id) {
        let Some((n, text)) = self.draft.take() else {
            return;
        };
        if to == Id::Field(n) {
            self.draft = Some((n, text));
            return;
        }
        if let Some(ask) = self.asks.get(n) {
            let new = ask.write(self.config(), text.trim());
            self.take(new);
        }
        self.dirty = true;
    }

    fn next_part(&mut self, back: bool) {
        let parts: Vec<Part> = menu::parts().collect();
        let at = parts.iter().position(|p| *p == self.part).unwrap_or(0);
        let step = if back { parts.len() - 1 } else { 1 };
        let part = parts[(at + step) % parts.len()];
        self.show(part);
        self.focus = self.focus.map(|_| Id::Part(part));
    }

    /// The one that takes the place of a piece that goes out.
    fn beside(&self, piece: Piece) -> Option<Piece> {
        let sides = menu::sides(self.config());
        let side = sides.iter().find(|s| s.contains(&piece))?;
        let at = side.iter().position(|p| *p == piece)?;
        let next = side.get(at + 1).or_else(|| side.get(at.checked_sub(1)?));
        next.copied()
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

    /// The parts, what they have, and the buttons of the header at the end.
    fn stops(&self) -> Vec<Target> {
        let (buttons, parts) = self.layout.fixed.split_at(3);
        let all = parts.iter().chain(&self.layout.moving).chain(buttons);
        all.filter(|t| t.id.stops() && self.enabled(t.id))
            .copied()
            .collect()
    }

    fn next_group(&mut self, back: bool) {
        let stops = self.stops();
        let mut groups: Vec<usize> = stops.iter().map(|t| t.group).collect();
        groups.dedup();
        let now = self.focus.filter(|_| self.focus_seen);
        let now = now.and_then(|id| self.layout.target(id)).map(|t| t.group);
        let at = now.and_then(|g| groups.iter().position(|o| *o == g));
        let count = groups.len();
        let next = match at {
            Some(at) if back => (at + count - 1) % count,
            Some(at) => (at + 1) % count,
            None if back => count - 1,
            None => 0,
        };
        let mut inside = stops.iter().filter(|t| t.group == groups[next]);
        let first = inside.clone().next().map(|t| t.id);
        // Of a group where one is chosen, that one.
        let chosen = inside.find(|t| self.chosen(t.id)).map(|t| t.id);
        if let Some(id) = chosen.or(first) {
            self.look_at(id);
        }
    }

    /// To the closest one of the same group in that direction; from a list to
    /// the one beside it, and out of what is chosen from a row, up and down.
    fn arrow(&mut self, key: Key) {
        let now = self.focus.filter(|_| self.focus_seen);
        let Some(now) = now.and_then(|id| self.layout.target(id)).copied() else {
            self.look_at(self.focus.unwrap_or(Id::Part(self.part)));
            return;
        };
        let stops = self.stops();
        let list = matches!(now.id, Id::Piece(_));
        let group: Vec<&Target> = stops
            .iter()
            .filter(|t| t.group == now.group || list && matches!(t.id, Id::Piece(_)))
            .collect();
        let (x, y) = now.rect.center();
        let ahead = |t: &&&Target| {
            let (tx, ty) = t.rect.center();
            let (dx, dy) = (tx - x, ty - y);
            match key {
                Key::Left => dx < -1.0 && (list || dy.abs() < CELL / 2.0),
                Key::Right => dx > 1.0 && (list || dy.abs() < CELL / 2.0),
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
        // At the end of a row, the next one; out of a group, the next group.
        let at = group.iter().position(|t| t.id == now.id);
        let next = closest.or_else(|| match (key, at) {
            (Key::Left, Some(at)) => at.checked_sub(1).map(|n| group[n].id),
            (Key::Right, Some(at)) => group.get(at + 1).map(|t| t.id),
            _ => None,
        });
        match next {
            Some(id) => self.look_at(id),
            None if key == Key::Right && matches!(now.id, Id::Part(_)) => self.next_group(false),
            None => {}
        }
    }

    /// Up and down in its list, and to the list beside it.
    fn move_piece(&mut self, piece: Piece, key: Key) {
        let sides = menu::sides(self.config());
        let count = menu::has_sides(self.config());
        let Some(side) = sides.iter().position(|s| s.contains(&piece)) else {
            return;
        };
        let at = sides[side].iter().position(|p| *p == piece).unwrap_or(0);
        let to = match key {
            Key::Up if at > 0 => (side, at - 1),
            Key::Up if side >= 2 => (side - 2, usize::MAX),
            Key::Down if at + 1 < sides[side].len() => (side, at + 1),
            Key::Down if side + 2 < count => (side + 2, 0),
            Key::Left if side % 2 == 1 => (side - 1, at),
            Key::Right if side % 2 == 0 => (side + 1, at),
            _ => return,
        };
        let new = menu::put(self.config(), piece, Some(to));
        self.take(new);
        self.look_at(Id::Piece(piece));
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
