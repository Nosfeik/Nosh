//! What the window knows and does, whatever draws it on the screen: pointer,
//! keys and time in, changes in the settings and a picture out.

use crate::anim::{MOVE, Motion, QUICK, Track, Tween};
use crate::canvas::{Canvas, Rect};
use crate::controls::{self, Control, Face, Maker};
use crate::fonts::{Cell, Fonts, Voice};
use crate::layout::{
    self, Id, Layer, Layout, Look, PLACES, Place, Plan, Pop, Search, Spec, Target,
};
use crate::look::Tones;
use crate::stage::{self, Key as SegKey, Seg, Stage};
use crate::terminal::{Glyph, read};
use crate::view::{self, Frame};
use nosh_config::describe::{self, Part};
use nosh_config::section::Piece;
use nosh_config::section::piece::PIECES;
use nosh_config::section::shape::{Fill, Frame as Holds, Rows};
use nosh_config::{Accent, Config, Depth, Mode, Store};
use nosh_preview::menu::{self, in_ours};
use nosh_preview::{Editor, Preview, What, clip};
use nosh_prompt::piece::{Group, kind, lacks};
use std::collections::HashMap;
use std::sync::mpsc::Receiver;
use tiny_skia::PixmapMut;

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
    /// What is in the clipboard, for [`App::paste`].
    Paste,
}

/// What the pointer should look like.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cursor {
    Arrow,
    Hand,
    /// Over something that can be taken elsewhere, and with it in the hand.
    Grab,
    Grabbing,
    Text,
}

/// A press that has not been let go.
#[derive(Debug, Clone, Copy)]
struct Press {
    id: Id,
    from: (f32, f32),
    when: f64,
}

/// Where a piece on its way would go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum To {
    /// Which side, and how many are before it there.
    Slot(usize, usize),
    /// Out of the prompt.
    Out,
}

impl To {
    const fn slot(self) -> Option<(usize, usize)> {
        match self {
            Self::Slot(side, at) => Some((side, at)),
            Self::Out => None,
        }
    }
}

/// A row of the prompt without the piece in the hand, to know where it would
/// go. In logical pixels.
#[derive(Debug, Clone)]
struct Line {
    middle: f32,
    /// Its two sides, and the middle of each of their pieces.
    sides: [(usize, Vec<f32>); 2],
    /// Where one side ends and the other starts.
    end: f32,
    start: f32,
}

#[derive(Debug, Clone)]
pub struct Drag {
    pub piece: Piece,
    /// From the corner of its letters to the pointer.
    grab: (f32, f32),
    /// It was farther than that, on its way to where it was taken from: what
    /// it has left to come to the hand.
    late: (Tween, Tween),
    lines: Vec<Line>,
    /// Nothing until it has moved.
    pub to: Option<To>,
    /// What was pressed, and where: let go close to it, it was a click.
    press: Press,
    /// How far over the hand it is, for what is under it to be seen.
    lift: Tween,
}

/// The pieces that most people want, before any group.
pub const BASIC: &[Piece] = &[
    Piece::Dir,
    Piece::Git,
    Piece::Vpn,
    Piece::Target,
    Piece::Result,
    Piece::Took,
    Piece::Time,
    Piece::Machine,
];

/// The groups of pieces as they are offered: a few of the engine's together,
/// so that none has only one or two.
const TABS: &[([&str; 2], &[Group])] = &[
    (["Básico", "Basic"], &[]),
    (["Pentest", "Pentest"], &[Group::Work]),
    (
        ["Sistema", "System"],
        &[Group::Shell, Group::System, Group::Git],
    ),
    (["Lenguajes", "Languages"], &[Group::Language]),
    (["Nubes", "Clouds"], &[Group::Cloud]),
    (["Tareas", "Tasks"], &[Group::Tool]),
];

/// The ones that somebody would look for in another group.
const ELSEWHERE: &[(Piece, usize)] = &[(Piece::Proxy, 1), (Piece::Jobs, 5)];

/// What the tools of the terminal do, in the place where they are.
const TOOLS: &[[&str; 2]] = &[
    ["Lista de archivos", "List of files"],
    ["Ver archivos", "Text of a file"],
];

/// The texts of one's own: each one is there once the one before is on.
const TEXTS: [Piece; 3] = [Piece::Text, Piece::Text2, Piece::Text3];

pub fn place_name(place: Place) -> &'static str {
    in_ours(match place {
        Place::Prompt => ["Prompt", "Prompt"],
        Place::Colors => ["Colores", "Colors"],
        Place::Commands => ["Comandos", "Commands"],
        Place::Tools => ["Herramientas", "Tools"],
    })
}

/// The size of the text of the interface, and those of the terminal's letters
/// in it.
pub const TEXT: f32 = 15.0;
pub const SAMPLE: f32 = 13.0;
pub const DRAWN: f32 = 14.0;
/// A sign alone is as big as the letters of the prompt.
pub const SIGN: f32 = 19.0;

/// The size of the letters of a sample.
pub fn letters_of(cells: &[Glyph]) -> f32 {
    if cells.len() <= 2 { SIGN } else { DRAWN }
}

/// The letters of the prompt that is edited: as big as they fit.
const LETTERS: [f32; 7] = [19.0, 18.0, 17.0, 16.0, 15.0, 14.0, 13.0];
/// The air of the terminal.
const PAD: f32 = 22.0;
/// How far a hand goes to take something, and for how long it holds it: less
/// is a hand that shakes. From so far on, it is a quick one.
const DRAG: f32 = 12.0;
const HOLD: f64 = 0.12;
const QUICK_HAND: f32 = 30.0;
/// Let go this close to where it was taken, it was a click.
const CLICK: f32 = 16.0;
/// How far over the hand a piece is.
const LIFT: f32 = 38.0;
/// How long the pointer is over something to choose before it is tried: one
/// that goes by does not change the prompt.
const LINGER: f64 = 0.12;
/// Two presses in less than this are one that was made twice.
const DOUBLE: f64 = 0.4;
/// How long what was chosen has company, if it is needed for it to be seen.
const PROOF: f64 = 1.5;
/// How long each letter takes to be typed.
const TYPE: f64 = 0.055;

/// Some colors on their way to others.
#[derive(Debug, Clone, Copy)]
struct Fade {
    from: Tones,
    to: Tones,
    at: Tween,
}

impl Fade {
    const fn new(tones: Tones) -> Self {
        Self {
            from: tones,
            to: tones,
            at: Tween::at(1.0),
        }
    }

    fn now(&self, now: f64) -> Tones {
        self.from.mixed(&self.to, self.at.value(now))
    }

    fn aim(&mut self, motion: &Motion, to: Tones) {
        if to == self.to {
            return;
        }
        *self = Self {
            from: self.now(motion.now),
            to,
            at: Tween::at(if motion.still { 1.0 } else { 0.0 }),
        };
        self.at.aim(motion.now, 1.0, MOVE);
    }
}

pub struct App {
    pub editor: Editor,
    store: Store,
    system: Option<Mode>,
    pub fonts: Fonts,
    pub place: Place,
    /// The piece whose options are open.
    pub open: Option<Piece>,
    /// The detail of the place is seen, and that of the piece that is open.
    pub more: bool,
    pub rest: bool,
    /// Which of the tools is seen.
    pub tool: usize,
    pub search: String,
    /// The group of pieces that is seen, among [`TABS`].
    pub tab: usize,
    /// What is being written in a field, until Enter.
    pub draft: Option<(usize, String)>,
    pub size: (f32, f32),
    pub scale: f32,
    scroll: f32,
    pop_scroll: f32,
    pointer: Option<(f32, f32)>,
    press: Option<Press>,
    pub drag: Option<Drag>,
    pub focus: Option<Id>,
    /// The mark is only seen while the keyboard is used.
    pub focus_seen: bool,
    pub layout: Layout,
    /// With the settings of the file.
    preview: Preview,
    /// What the terminal shows when it is not that: the settings with what is
    /// under the pointer.
    trial: Option<(Id, Config)>,
    /// What the pointer has come over and is not tried yet, and since when.
    lingers: Option<(usize, f64)>,
    /// See `stand`.
    beside: Option<f64>,
    /// How far the content was before its detail was asked for.
    back: f32,
    /// Until when, and where, a press does nothing.
    guard: Option<((f32, f32), f64)>,
    /// Until when what was just chosen has company.
    proof: Option<f64>,
    /// The piece that is in the terminal only for company.
    guest: Option<Piece>,
    look: Fade,
    screen: Fade,
    /// What there is to choose: the first ones, the detail of the place, and
    /// from `own` on, the options of the piece that is open.
    pub controls: Vec<Control>,
    first: usize,
    own: usize,
    /// How many of the options of a piece are seen at once.
    main: usize,
    /// Where the options of the piece come from: it stays though the piece
    /// changes.
    root: (f32, f32),
    /// Something in the place is not nosh's own.
    unlike: bool,
    /// The pieces on sight, and what each one says.
    tiles: Vec<Piece>,
    samples: HashMap<Piece, Vec<Glyph>>,
    pub motion: Motion,
    pub stage: Stage,
    letters: f32,
    /// With little room, the command in the terminal is a short one: a long one
    /// takes the place of the pieces at its right.
    short: bool,
    /// Since when a command is being typed in the terminal.
    typing: Option<f64>,
    written: usize,
    /// What the desktop says about things that move, when it answers.
    calm: Option<Receiver<bool>>,
    moving: bool,
    /// Something changed since it was drawn.
    pub dirty: bool,
    /// The settings are others: their file may be new.
    pub wrote: bool,
}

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
            place: Place::Prompt,
            open: None,
            more: false,
            rest: false,
            tool: 0,
            search: String::new(),
            tab: 0,
            draft: None,
            size: layout::SIZE,
            scale: 1.0,
            scroll: 0.0,
            pop_scroll: 0.0,
            pointer: None,
            press: None,
            drag: None,
            focus: None,
            focus_seen: false,
            layout: Layout::default(),
            preview,
            trial: None,
            lingers: None,
            beside: None,
            back: 0.0,
            guard: None,
            proof: None,
            guest: None,
            look: Fade::new(tones),
            screen: Fade::new(tones),
            controls: Vec::new(),
            first: 0,
            own: 0,
            main: 0,
            root: (0.0, 0.0),
            unlike: false,
            tiles: Vec::new(),
            samples: HashMap::new(),
            motion: Motion::default(),
            stage: Stage::default(),
            letters: LETTERS[0],
            short: false,
            typing: None,
            written: usize::MAX,
            calm: None,
            moving: false,
            dirty: true,
            wrote: false,
        };
        app.ask();
        app.restage(&HashMap::new());
        app
    }

    /// Whether things move, and who may still say that they do not.
    pub fn animate(&mut self, still: bool, calm: Option<Receiver<bool>>) {
        self.motion.still = still;
        self.calm = calm;
        self.retype();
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

    // ------------------------------------------------------------ time

    /// It is this time now, in seconds from any other. Says itself whether
    /// there is something to draw.
    pub fn tick(&mut self, now: f64) {
        self.motion.now = now;
        if let Some(Ok(still)) = self.calm.as_ref().map(Receiver::try_recv) {
            self.motion.still |= still;
            self.calm = None;
        }
        self.follow();
        self.stand();
        if self.guest.is_some() != self.wants_company() && self.drag.is_none() {
            self.restage(&HashMap::new());
        }
        if self.lingers.is_some_and(|(_, since)| now - since >= LINGER) {
            self.try_out();
        }
        self.dirty |= self.moving || self.typed() != self.written;
    }

    /// When it has to be woken up, though nobody does anything: while a
    /// command is being typed, or something is about to be tried or to go.
    pub fn wake(&self) -> Option<f64> {
        let typed = self.typed();
        let types = self
            .typing
            .filter(|_| typed < self.command().chars().count());
        let types = types.map(|start| start + (typed + 1) as f64 * TYPE);
        let proof = self.proof.filter(|until| self.motion.now < *until);
        let proof = proof.filter(|_| self.guest.is_some());
        let lingers = self.lingers.map(|(_, since)| since + LINGER);
        let beside = self.beside.map(|since| since + LINGER);
        let beside = beside.filter(|at| self.motion.now < *at);
        let all = [types, proof, lingers, beside].into_iter().flatten();
        all.min_by(f64::total_cmp)
    }

    /// Something is still on its way.
    pub fn moving(&self) -> bool {
        self.moving
    }

    fn busy(&self) -> bool {
        let now = self.motion.now;
        let late = |d: &Drag| {
            let all = [d.late.0, d.late.1, d.lift];
            all.iter().any(|tween| !tween.done(now))
        };
        self.motion.busy()
            || self.stage.busy(now)
            || self.drag.as_ref().is_some_and(late)
            || !self.look.at.done(now)
            || !self.screen.at.done(now)
    }

    /// The command that is seen in the terminal.
    fn command(&self) -> &'static str {
        match self.place {
            Place::Prompt | Place::Colors | Place::Commands if self.short => "ls",
            Place::Prompt | Place::Colors => nosh_preview::SAMPLE,
            Place::Commands => "nxc smb 10.10.11.42 -u svc_web",
            Place::Tools => "",
        }
    }

    /// How much of it is written.
    pub fn typed(&self) -> usize {
        let all = self.command().chars().count();
        match self.typing {
            Some(start) if !self.motion.still => {
                let since = (self.motion.now - start).max(0.0);
                ((since / TYPE + 1e-6) as usize).min(all)
            }
            _ => all,
        }
    }

    /// Writes the command again, for its colors to be seen one by one.
    fn retype(&mut self) {
        self.typing = Some(self.motion.now + 0.3);
    }

    // ------------------------------------------------------------ colors

    pub fn tones(&self) -> Tones {
        self.look.now(self.motion.now)
    }

    /// Those of the terminal, which has the ones under the pointer.
    pub fn screen(&self) -> Tones {
        self.screen.now(self.motion.now)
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
        if let Some((piece, to)) = self.drag.as_ref().and_then(|d| Some((d.piece, d.to?))) {
            return self.with(&menu::put(self.config(), piece, to.slot()));
        }
        match &self.trial {
            Some((_, config)) => self.with(config),
            None => self.preview.of(&self.preview.config),
        }
    }

    /// Since when the pointer is where something that goes between two pieces is
    /// chosen, also on what is already chosen. Going by is not being there.
    fn stand(&mut self) {
        let about = |t: &&Target| {
            let control = view::of(t.id).and_then(|n| self.controls.get(n));
            control.is_some_and(|c| controls::needs_two(&c.ask.key))
        };
        let there = self.pointer.is_some_and(|(x, y)| {
            let view = self.layout.view.holds(x, y);
            let pop = self.layout.pop.is_some_and(|pop| pop.holds(x, y));
            let mut mine = self.layout.targets.iter().filter(about);
            let near = |t: &Target| t.rect.inset(-layout::GAP / 2.0 - 1.0).holds(x, y);
            view && !pop && mine.any(near)
        });
        let now = self.motion.now;
        self.beside = there.then(|| self.beside.unwrap_or(now));
    }

    /// Something that goes between two pieces is being chosen, or just was.
    /// With only one there would be nothing to see, and it has company
    /// meanwhile: fainter, because it is not in the prompt.
    fn wants_company(&self) -> bool {
        if self.place != Place::Prompt || self.drag.is_some() {
            return false;
        }
        let about = |id: Id| {
            let control = view::of(id).and_then(|n| self.controls.get(n));
            control.is_some_and(|c| controls::needs_two(&c.ask.key))
        };
        let wanted = self.proof.is_some_and(|until| self.motion.now < until)
            || self
                .draft
                .as_ref()
                .is_some_and(|(n, _)| about(Id::Field(*n)))
            || self.focus_seen && self.focus.is_some_and(about)
            || self
                .beside
                .is_some_and(|since| self.motion.now - since >= LINGER);
        wanted && self.seen().with_company().is_some()
    }

    // ------------------------------------------------------------ what there is

    pub fn resize(&mut self, size: (f32, f32), scale: f32) {
        if (size, scale) == (self.size, self.scale) {
            return;
        }
        if scale != self.scale {
            self.fonts.clear();
        }
        (self.size, self.scale) = (size, scale);
        // It is not something that moves: it is there with the window.
        let still = std::mem::replace(&mut self.motion.still, true);
        self.arrange();
        self.restage(&HashMap::new());
        if let Some(piece) = self.open {
            self.root = self.under(piece);
        }
        self.settle();
        self.motion.still = still;
    }

    /// Without room at the end that nothing is in.
    fn settle(&mut self) {
        self.scroll = self.scroll.min(self.layout.need);
        self.pop_scroll = self.pop_scroll.min(self.layout.pop_need);
        self.arrange();
    }

    /// Something in the settings is another: everything is worked out again.
    fn refresh(&mut self, born: &HashMap<Piece, (f32, f32)>) {
        self.wrote = true;
        let mode = self.system_mode();
        let config = self.editor.resolved(&self.store);
        self.preview = Preview::new(&config, mode, Depth::True, self.preview.canvas);
        let tones = Tones::new(&self.preview.theme.palette, mode);
        self.look.aim(&self.motion, tones);
        self.samples.clear();
        // The options of one with nothing to say are where that is written.
        if self.open.is_some_and(|p| !self.on(p) && !self.lacks(p)) {
            self.open = None;
        }
        self.trial = None;
        self.ask();
        self.restage(born);
        self.try_out();
    }

    /// Works out what there is to choose.
    fn ask(&mut self) {
        let with = |config: &Config| self.with(config);
        let maker = Maker {
            config: self.config(),
            preview: &self.preview,
            with: &with,
            system: self.system_mode(),
            tones: self.look.to,
        };
        let (mut all, first) = controls::of_place(&maker, self.place, self.tool);
        let own = all.len();
        let mut main = 0;
        if let Some(piece) = self.open {
            let (mine, seen) = controls::of_piece(&maker, piece);
            all.extend(mine);
            main = seen;
        }
        (self.controls, self.first, self.own) = (all, first, own);
        self.main = main;
        self.unlike = self.reset_all() != *self.config();
        self.arrange();
    }

    /// The boxes there are now, and how many there can be: the ones that come
    /// with others have their room already.
    fn found(&self) -> (Vec<Piece>, usize) {
        if self.place != Place::Prompt {
            return (Vec::new(), 0);
        }
        if !self.search.trim().is_empty() {
            // The ones that are on too: they are looked for to be turned off.
            let mut none = self.config().clone();
            none.prompt.pieces.clear();
            none.prompt.lists = Default::default();
            let mut found = menu::spare(&none, None, &self.search);
            found.retain(|piece| self.has_come(*piece));
            return (found, 0);
        }
        let groups = TABS[self.tab.min(TABS.len() - 1)].1;
        if groups.is_empty() {
            return (BASIC.to_vec(), 0);
        }
        let mine = |piece: &Piece| match ELSEWHERE.iter().find(|e| e.0 == *piece) {
            Some((_, tab)) => *tab == self.tab,
            None => groups.contains(&kind(*piece).group),
        };
        let all = PIECES.iter().map(|p| p.1).filter(mine);
        let all: Vec<Piece> = all.filter(|p| !BASIC.contains(p)).collect();
        let count = all.len();
        let there = all.into_iter().filter(|p| self.has_come(*p));
        (there.collect(), count)
    }

    /// Whether a box is there: of the texts of one's own, the next one comes
    /// when the one before is on.
    fn has_come(&self, piece: Piece) -> bool {
        let at = TEXTS.iter().position(|t| *t == piece);
        let before = at.and_then(|at| at.checked_sub(1));
        before.is_none_or(|before| self.on(TEXTS[before]) || self.on(piece))
    }

    fn arrange(&mut self) {
        let (tiles, room) = self.found();
        self.tiles = tiles;
        let tabs = self.tabs();
        let fonts = &mut self.fonts;
        let mut long = |text: &str| fonts.shape(Voice::Bold, TEXT, text).1;
        let places = PLACES.map(|place| long(place_name(place)));
        let tabs: Vec<f32> = tabs.iter().map(|name| long(name)).collect();
        let more = long(in_ours(["Menos", "Less"])) + 62.0;
        let buttons = [more, long(in_ours(["Restablecer", "Reset"])) + 62.0];
        let mut specs = Vec::new();
        // The column of the names is of all of them, though some are not seen.
        let mut names: f32 = 0.0;
        for (n, control) in self.controls.iter().enumerate() {
            let title = if control.title.is_empty() {
                0.0
            } else {
                long(control.title)
            };
            if n < self.own && !matches!(control.look, Look::Samples | Look::Wide) {
                names = names.max(title + 18.0);
            }
            let pop = n >= self.own && control.look == Look::Chips && control.width == 0.0;
            let widths = match control.look {
                Look::Switch => vec![control.width],
                _ if pop => vec![Self::pop_width(control); control.faces.len()],
                _ => {
                    let each = control.faces.iter().map(|face| match face {
                        _ if control.width > 0.0 => control.width,
                        Face::Name(name) => (long(name) + 32.0).max(56.0),
                        Face::Named(_, name) => long(name) + 54.0,
                        Face::Hue(..) => 45.0,
                        _ => 60.0,
                    });
                    each.map(f32::ceil).collect()
                }
            };
            specs.push(Spec {
                look: control.look,
                title,
                widths,
                joined: control.joined,
                auto: control.ask.answers().len() == 3,
                said: control.said(),
            });
        }
        let pop = self.open.map(|piece| Pop {
            piece,
            from: self.root,
            scroll: self.pop_scroll,
            first: self.main,
            more: self.rest,
        });
        self.layout = layout::layout(&Plan {
            size: self.size,
            places,
            stage: self.stage_height(),
            scroll: self.scroll,
            tabs: &tabs,
            search: match (self.place, self.search.is_empty()) {
                (Place::Prompt, true) => Search::Empty,
                (Place::Prompt, false) => Search::Full,
                _ => Search::None,
            },
            tiles: &self.tiles,
            room,
            specs: &specs,
            names,
            first: self.first,
            own: self.own,
            more: self.more,
            buttons,
            pop,
        });
        (self.scroll, self.pop_scroll) = (self.layout.scroll, self.layout.pop_scroll);
        self.grips();
        for piece in self.tiles.clone() {
            if !self.samples.contains_key(&piece) {
                let said = clip(&self.preview.piece(piece), 40);
                self.samples.insert(piece, read(&said));
            }
        }
        self.dirty = true;
    }

    /// How long each answer of an option of a piece is: as many in a row as
    /// there can be, and the same whatever they say.
    fn pop_width(control: &Control) -> f32 {
        let drawn = matches!(control.faces.first(), Some(Face::Drawn(_)));
        let count = if drawn || control.faces.len() == 2 {
            2.0
        } else {
            3.0
        };
        ((layout::POP_ROOM - layout::GAP * (count - 1.0)) / count).floor()
    }

    pub fn sample(&self, piece: Piece) -> &[Glyph] {
        self.samples.get(&piece).map_or(&[], Vec::as_slice)
    }

    /// Whether anything was found.
    pub fn nothing_found(&self) -> bool {
        self.place == Place::Prompt && self.tiles.is_empty()
    }

    /// The point under a piece of the prompt, where its options come from.
    fn under(&self, piece: Piece) -> (f32, f32) {
        let stage = self.layout.stage;
        let place = self.stage.place(piece).zip(self.stage.cell);
        place.map_or(
            (stage.center().0, stage.bottom() - 20.0),
            |((x, y, w), cell)| {
                let real = |v: i32| v as f32 / self.scale;
                let x = stage.x + real(x) + real(w) / 2.0;
                (x, stage.y + real(y + cell.height) + 20.0)
            },
        )
    }

    // ------------------------------------------------------------ the terminal

    fn stage_height(&self) -> f32 {
        // Less of it in a window without room for more.
        let short = self.size.1 < 700.0;
        match (self.place, short) {
            (Place::Prompt, false) => 156.0,
            (Place::Prompt, true) => 124.0,
            (Place::Tools, false) => 268.0,
            (_, false) => 226.0,
            (_, true) => 168.0,
        }
    }

    /// The size of the terminal in real pixels.
    fn room(&self) -> (i32, i32) {
        let stage = self.layout.stage;
        let real = |v: f32| (v * self.scale).round() as i32;
        (real(stage.w), real(stage.h))
    }

    fn cell(&self, letters: f32) -> Cell {
        self.fonts.cell(letters * self.scale, 0, 1)
    }

    /// What the terminal has, with letters of a size, and whether all that is
    /// on is seen.
    fn segments(&self, preview: &Preview, cell: Cell) -> (Vec<Seg>, bool) {
        let (width, height) = self.room();
        let pad = (PAD * self.scale).round() as i32;
        let columns = ((width - 2 * pad) / cell.width).max(1) as usize;
        let preview = preview.wide(columns);
        let most = ((height - pad) / cell.height).max(1) as usize;
        let mut lines: Vec<String> = Vec::new();
        let apart = preview.config.prompt.spacing;
        let add = |lines: &mut Vec<String>, block: Vec<String>| {
            lines.extend(block);
            if apart {
                lines.push(String::new());
            }
        };
        let rows = match self.place {
            Place::Tools => Vec::new(),
            _ => {
                // The sign for root is seen as root.
                let root = |n: usize| {
                    let control = self.controls.get(n);
                    control.is_some_and(|c| c.ask.key == "sign-root")
                };
                let root = self.draft.as_ref().is_some_and(|(n, _)| root(*n));
                preview.stage_as(self.command(), root)
            }
        };
        match self.place {
            Place::Prompt => {}
            Place::Colors => {
                for (line, time) in [
                    ("sudo nmap -sC -sV -p 80,443 10.10.11.0/24 -oA web", "14:26"),
                    (
                        "gobster dir -u http://10.10.12.42/ -w /usr/share/wordlist/common.txt --treads 50",
                        "14:30",
                    ),
                ] {
                    add(&mut lines, vec![preview.past(line, time)]);
                }
            }
            Place::Commands => {
                // The last one is the prompt, which is drawn apart.
                let mut history = preview.history();
                history.pop();
                for block in history {
                    add(&mut lines, block);
                }
            }
            Place::Tools => {
                lines = preview.tool(["lsd", "bat"][self.tool.min(1)]);
            }
        }
        // The oldest go first, as in a terminal.
        let free = most.saturating_sub(rows.len());
        if self.place == Place::Tools {
            lines.truncate(free.max(1));
        } else {
            let old = lines.len().saturating_sub(free);
            lines.drain(..old);
        }
        let count = (lines.len() + rows.len()) as i32;
        let top = ((height - count * cell.height) / 2).max(pad / 4);
        let mut all: Vec<Seg> = Vec::new();
        let start = rows.len() as i32;
        for (n, line) in lines.iter().enumerate() {
            let cells = read(&clip(line, columns));
            if !cells.is_empty() {
                all.push(Seg {
                    // From the bottom, where the prompt is.
                    key: SegKey::Line(lines.len() - n),
                    x: pad,
                    y: top + n as i32 * cell.height,
                    cells,
                    guest: false,
                });
            }
        }
        let corner = (pad, top + (count - start) * cell.height);
        let typed = self.command().chars().count();
        let seen: usize = rows.iter().map(|r| r.pieces.len()).sum();
        let whole = self.place == Place::Tools || seen >= preview.config.prompt.wanted().len();
        all.extend(stage::cut(&rows, cell, corner, typed));
        (all, whole)
    }

    /// Puts in the terminal what it has to show now. A piece in `born` comes
    /// from there.
    fn restage(&mut self, born: &HashMap<Piece, (f32, f32)>) {
        let mut preview = self.seen();
        self.guest = None;
        if self.wants_company()
            && let Some((config, guest)) = preview.with_company()
        {
            preview = self.with(&config);
            self.guest = Some(guest);
        }
        let before = (self.letters, self.short);
        let most = match self.place {
            Place::Prompt => LETTERS[0],
            _ => 16.0,
        };
        let sizes: Vec<(f32, bool)> = match self.place {
            Place::Tools => vec![(14.0, false)],
            _ => {
                // What is only tried, or in the hand, has less room and never
                // more; and the command goes before any piece does.
                let held = self.drag.is_some();
                let tried = held || self.trial.is_some();
                let most = if tried { self.letters } else { most };
                let all = LETTERS.into_iter().filter(|size| *size <= most);
                let long = all.clone().filter(|_| !tried || !self.short);
                let long = long.take(if held { 1 } else { LETTERS.len() });
                let long = long.map(|size| (size, false));
                long.chain(all.map(|size| (size, true))).collect()
            }
        };
        let mut wraps = true;
        let mut found = (before.0, Vec::new());
        for (size, short) in sizes {
            self.short = short;
            let (segs, whole) = self.segments(&preview, self.cell(size));
            found = (size, segs);
            if whole {
                wraps = false;
                break;
            }
        }
        let (letters, mut segs) = found;
        if wraps {
            segs = self.wrapped(&preview, self.cell(letters)).unwrap_or(segs);
        }
        for seg in &mut segs {
            seg.guest = matches!(seg.key, SegKey::Piece(p) if Some(p) == self.guest);
        }
        if self.place != Place::Tools && self.trial.is_none() && self.drag.is_none() {
            self.letters = letters;
        }
        self.stage
            .show(segs, self.cell(letters), &self.motion, born);
        let tones = Tones::new(&preview.theme.palette, self.system_mode());
        self.screen.aim(&self.motion, tones);
        self.grips();
        self.dirty = true;
    }

    /// The prompt as it would be in a wider terminal, in as many rows of this one
    /// as it takes.
    fn wrapped(&self, preview: &Preview, cell: Cell) -> Option<Vec<Seg>> {
        let (width, height) = self.room();
        let pad = (PAD * self.scale).round() as i32;
        let count = preview.config.prompt.wanted().len();
        let mut wide = (8..30).map(|n| preview.wide(n * 10).stage(self.command()));
        let rows = wide.find(|rows| rows.iter().map(|r| r.pieces.len()).sum::<usize>() >= count)?;
        let typed = self.command().chars().count();
        let mut segs = stage::cut(&rows, cell, (pad, 0), typed);
        stage::wrap(&mut segs, cell, (pad, width - pad));
        let tall = segs.iter().map(|s| s.y + cell.height).max()?;
        let top = ((height - tall) / 2).max(4);
        segs.iter_mut().for_each(|seg| seg.y += top);
        Some(segs)
    }

    /// Where each piece of the prompt can be taken from.
    fn grips(&mut self) {
        let (stage, scale) = (self.layout.stage, self.scale);
        let Some(cell) = self.stage.cell else { return };
        let mut rows: Vec<layout::Pieces> = Vec::new();
        let real = |v: i32| v as f32 / scale;
        for seg in &self.stage.segs {
            let SegKey::Piece(piece) = seg.key else {
                continue;
            };
            if seg.guest {
                continue;
            }
            let Some((x, y, w)) = self.stage.place(piece) else {
                continue;
            };
            let top = stage.y + real(y);
            let one = (piece, stage.x + real(x), stage.x + real(x + w));
            match rows.iter_mut().find(|r| (r.1 - top).abs() < 1.0) {
                Some(row) => row.0.push(one),
                None => rows.push((vec![one], top, top + real(cell.height))),
            }
        }
        rows.sort_by(|a, b| a.1.total_cmp(&b.1));
        for row in &mut rows {
            row.0.sort_by(|a, b| a.1.total_cmp(&b.1));
        }
        let pieces = layout::grips(&rows, &stage);
        self.layout.set_pieces(&pieces);
    }

    // ------------------------------------------------------------ the files

    /// Some file changed.
    pub fn reload(&mut self) {
        let bar = self.store.reload();
        if self.editor.reload() || bar {
            self.refresh(&HashMap::new());
        }
    }

    // ------------------------------------------------------------ what is on

    /// Whether it is in the prompt. One that says what it is told to is not
    /// until there is something to say: the shell would draw nothing.
    pub fn on(&self, piece: Piece) -> bool {
        self.config().prompt.wanted().contains(&piece) && !self.lacks(piece)
    }

    fn lacks(&self, piece: Piece) -> bool {
        lacks(&self.config().prompt, piece)
    }

    /// Whether it is on, or the chosen one of its group.
    pub fn chosen(&self, id: Id) -> bool {
        match id {
            Id::Place(place) => place == self.place,
            Id::Choice(n, at) => self.controls.get(n).is_some_and(|c| c.ask.now == Some(at)),
            Id::Switch(n) => self.controls.get(n).is_some_and(Control::on),
            Id::Field(n) => {
                let own = self.controls.get(n).is_some_and(|c| c.ask.now.is_some());
                own && !matches!(self.draft, Some((m, _)) if m == n)
            }
            Id::Tab(n) if self.place == Place::Tools => n == self.tool,
            Id::Tab(n) => n == self.tab && self.search.is_empty(),
            Id::Rest => self.rest,
            Id::Toggle(piece) | Id::Off(piece) => self.on(piece),
            Id::Piece(piece) => self.open == Some(piece),
            Id::More => self.more,
            _ => false,
        }
    }

    pub fn enabled(&self, id: Id) -> bool {
        match id {
            Id::Undo => self.editor.can_undo(),
            Id::Reset => self.unlike,
            Id::Own(piece) => self.config().prompt.of(piece).is_some(),
            Id::Less(n) => self.number(n).is_some_and(|(now, _)| now > 0),
            Id::Bigger(n) => self.number(n).is_some_and(|(now, most)| now < most),
            _ => true,
        }
    }

    pub fn number(&self, n: usize) -> Option<(u32, u32)> {
        match self.controls.get(n)?.ask.takes {
            What::Number(now, most) => Some((now, most)),
            _ => None,
        }
    }

    // ------------------------------------------------------------ doing

    /// Everything of the place back to where it starts: the prompt, to the
    /// folder and the sign; the rest, to nosh's own.
    fn reset_all(&self) -> Config {
        let parts: &[Part] = match self.place {
            Place::Prompt => &[],
            Place::Colors => &[Part::Palette],
            Place::Commands => &[Part::Past, Part::Line],
            Place::Tools => &[Part::Tools],
        };
        let mut config = self.config().clone();
        for part in parts {
            config = menu::reset(&config, *part);
        }
        let own = Config::default();
        match self.place {
            Place::Prompt => {
                describe::minimal(&mut config);
                config.prompt.charset = own.prompt.charset;
                config.prompt.joint_color = own.prompt.joint_color;
                config.prompt.sign_color = own.prompt.sign_color;
                config.prompt.sign_root = own.prompt.sign_root;
            }
            Place::Colors => config.look.colors = own.look.colors,
            _ => {}
        }
        config
    }

    /// The settings with something done, for what changes them.
    fn done(&self, id: Id) -> Option<Config> {
        let config = self.config();
        let new = match id {
            // The one it has is not written again, though it was said in
            // another way.
            Id::Choice(..) if self.chosen(id) => return None,
            Id::Choice(n, at) => self.controls.get(n)?.ask.answer(config, at),
            Id::Switch(n) => {
                let control = self.controls.get(n)?;
                control.ask.answer(config, control.other())
            }
            Id::Auto(n) => self.controls.get(n)?.ask.answer(config, 0),
            Id::Toggle(piece) | Id::Off(piece) => {
                let to = (!self.on(piece)).then(|| menu::home(config, piece));
                menu::put(config, piece, to)
            }
            Id::Own(piece) => {
                let mut new = config.clone();
                new.prompt.own.remove(&piece);
                // Without its text it has nothing to be there for.
                if lacks(&new.prompt, piece) {
                    new = menu::put(&new, piece, None);
                }
                new
            }
            Id::Reset => self.reset_all(),
            Id::Less(n) | Id::Bigger(n) => {
                let (now, most) = self.number(n)?;
                let to = if id == Id::Less(n) {
                    now.saturating_sub(1)
                } else {
                    (now + 1).min(most)
                };
                self.controls.get(n)?.ask.write(config, &to.to_string())
            }
            _ => return None,
        };
        let new = self.together(id, new);
        (new != *config).then_some(new)
    }

    /// What is chosen is always seen: a background from side to side, most of
    /// the frames and what fills the line are only for a line of its own, and
    /// the ends are those of a background. Choosing one brings what it needs,
    /// and what needed what is taken away goes with it.
    fn together(&self, id: Id, mut new: Config) -> Config {
        let key = view::of(id).and_then(|n| self.controls.get(n));
        let key = key.map_or("", |c| c.ask.key.as_str());
        let shape = new.prompt.shape();
        let own = &mut new.prompt.reshape;
        if key == "ends" && !matches!(shape.fill, Fill::Soft | Fill::Solid) {
            own.fill = Some(Fill::Solid);
        }
        if shape.rows != Rows::One {
            return new;
        }
        let band = shape.fill == Fill::Band;
        let frame = matches!(shape.frame, Holds::Left | Holds::Right | Holds::Both);
        if key == "gap" || key == "fill" && band || key == "frame" && frame {
            own.rows = Some(Rows::Above);
            return new;
        }
        if band && key != "ends" {
            own.fill = Some(Fill::None);
        }
        if frame && key == "rows" {
            own.frame = Some(Holds::None);
        }
        new
    }

    /// The options of a piece that says what one writes, with the place to
    /// write it at hand.
    fn ask_for(&mut self, piece: Piece) {
        self.enter(Some(piece));
        let key = format!("piece.{}.value", piece.name());
        let mut all = self.controls.iter();
        if let Some(n) = all.position(|c| c.ask.key == key) {
            self.draft = Some((n, String::new()));
            self.focus = Some(Id::Field(n));
        }
        self.dirty = true;
    }

    /// The settings with something written in a field. A piece that had nothing
    /// to say is in the prompt from then on, and out of it when it has nothing
    /// again.
    fn written(&self, n: usize, text: &str) -> Option<Config> {
        let ask = &self.controls.get(n)?.ask;
        let new = if text.is_empty() {
            self.without(&ask.key)
        } else {
            ask.write(self.config(), text)
        };
        let Some(piece) = self.open.filter(|_| n >= self.own) else {
            return Some(new);
        };
        let there = new.prompt.wanted().contains(&piece);
        Some(match (lacks(&new.prompt, piece), there) {
            (true, true) => menu::put(&new, piece, None),
            (false, false) if self.lacks(piece) => {
                let home = menu::home(&new, piece);
                menu::put(&new, piece, Some(home))
            }
            _ => new,
        })
    }

    /// Shows in the terminal what is under the pointer or under the mark of the
    /// keyboard, as if it was chosen.
    fn try_out(&mut self) {
        self.stand();
        if self.drag.is_some() {
            return;
        }
        // What is being written is seen as it is written.
        if let Some((n, text)) = &self.draft {
            let id = Id::Field(*n);
            let text = Some(text.trim()).filter(|text| !text.is_empty());
            let new = text.and_then(|text| Some((id, self.written(*n, text)?)));
            let new = new.filter(|(_, config)| config != self.config());
            if new != self.trial {
                self.trial = new;
                self.restage(&HashMap::new());
            }
            return;
        }
        let hover = self.hover();
        let id = hover.or(self.focus.filter(|_| self.focus_seen));
        // Between two answers of the same row, the last one is still tried:
        // nothing blinks as the pointer goes over them.
        if id.is_none() && self.between() {
            return;
        }
        let id = id.filter(|id| matches!(id, Id::Choice(..)));
        let row = |id: Option<Id>| id.and_then(view::of);
        let now = row(self.trial.as_ref().map(|t| t.0));
        // Going by is not choosing: the first one of a row waits a moment.
        let waits = match (row(id), hover.is_some()) {
            (Some(n), true) if now != Some(n) => {
                let same = self.lingers.filter(|l| l.0 == n);
                let (_, since) = same.unwrap_or((n, self.motion.now));
                self.lingers = Some((n, since));
                self.motion.now - since < LINGER
            }
            _ => false,
        };
        if !waits {
            self.lingers = None;
        }
        let id = id.filter(|_| !waits);
        if id != self.trial.as_ref().map(|t| t.0) {
            let had = self.trial.is_some();
            self.trial = id.and_then(|id| Some((id, self.done(id)?)));
            if had || self.trial.is_some() {
                self.restage(&HashMap::new());
            }
        }
    }

    /// The pointer is in the room of what is being tried.
    fn between(&self) -> bool {
        let (Some((Id::Choice(n, _), _)), Some((x, y))) = (&self.trial, self.pointer) else {
            return false;
        };
        let mine = |t: &&Target| matches!(t.id, Id::Choice(m, _) if m == *n);
        let mut all = self.layout.targets.iter().filter(mine).map(|t| t.rect);
        all.any(|rect| rect.inset(-layout::GAP).holds(x, y))
    }

    /// What pressing something does.
    fn activate(&mut self, id: Id) -> Reply {
        if !self.enabled(id) {
            return Reply::Nothing;
        }
        match id {
            Id::Close => return Reply::Close,
            Id::Undo => self.undo(),
            Id::Place(place) => self.show(place),
            Id::More => {
                self.more = !self.more;
                self.motion.put(Track::Detail(false), 0.0);
                self.arrange();
                // The detail comes from under it: it goes up for it to be seen,
                // and back to where it was.
                let view = self.layout.view.y;
                let to = self.layout.rect(Id::More).map_or(0.0, |r| r.y - view - 6.0);
                if self.more {
                    self.back = self.scroll;
                    self.scroll = (self.scroll + to).clamp(0.0, self.layout.need);
                } else {
                    self.scroll = self.back;
                }
                self.guard();
                self.arrange();
            }
            Id::Rest => {
                self.rest = !self.rest;
                self.motion.put(Track::Detail(true), 0.0);
                self.arrange();
                let view = self.layout.pop_view.y;
                let to = self.layout.rect(Id::Rest).map_or(0.0, |r| r.y - view - 4.0);
                self.pop_scroll = if self.rest {
                    (self.pop_scroll + to).clamp(0.0, self.layout.pop_need)
                } else {
                    0.0
                };
                self.guard();
                self.arrange();
            }
            Id::Clear => {
                self.search.clear();
                self.focus = Some(Id::Search);
                self.arrange();
            }
            Id::Tab(n) if self.place == Place::Tools => self.take_up(n),
            Id::Tab(n) => self.look_in(n),
            Id::Toggle(piece) | Id::Off(piece) if self.lacks(piece) => self.ask_for(piece),
            Id::Piece(piece) if self.open == Some(piece) => self.enter(None),
            Id::Piece(piece) => self.enter(Some(piece)),
            Id::Search => self.dirty = true,
            Id::Field(n) => {
                if let Some(What::Text(now)) = self.controls.get(n).map(|c| &c.ask.takes) {
                    self.draft = Some((n, now.clone()));
                }
                self.dirty = true;
            }
            _ => {
                let Some(new) = self.done(id) else {
                    return Reply::Nothing;
                };
                let born = match id {
                    Id::Toggle(piece) if !self.on(piece) => self.born(piece),
                    _ => HashMap::new(),
                };
                let key = view::of(id).and_then(|n| self.controls.get(n));
                if key.is_some_and(|c| controls::needs_two(&c.ask.key)) {
                    self.proof = Some(self.motion.now + PROOF);
                }
                self.take(new, &born);
            }
        }
        Reply::Nothing
    }

    /// A piece that is turned on comes from its box, which is where it was.
    fn born(&self, piece: Piece) -> HashMap<Piece, (f32, f32)> {
        let (Some(tile), stage) = (self.layout.rect(Id::Toggle(piece)), self.layout.stage) else {
            return HashMap::new();
        };
        let (x, y) = view::sample_at(&tile);
        let place = (
            (x - stage.x) * self.scale,
            (y - 10.0 - stage.y) * self.scale,
        );
        HashMap::from([(piece, place)])
    }

    fn take(&mut self, new: Config, born: &HashMap<Piece, (f32, f32)>) {
        let changed = self.editor.choose(|config| *config = new);
        self.changed(changed, born);
    }

    fn changed(&mut self, changed: bool, born: &HashMap<Piece, (f32, f32)>) {
        if changed || self.editor.trouble().is_some() {
            self.refresh(born);
        }
        self.lost();
    }

    /// The one that had the mark may not be there any more.
    fn lost(&mut self) {
        if self.focus.is_some_and(|id| self.layout.rect(id).is_none()) {
            self.focus = None;
        }
    }

    pub fn show(&mut self, place: Place) {
        if place == self.place {
            if self.open.is_some() {
                self.enter(None);
            }
            return;
        }
        self.place = place;
        (self.more, self.rest, self.open) = (false, false, None);
        (self.lingers, self.proof) = (None, None);
        (self.scroll, self.pop_scroll) = (0.0, 0.0);
        (self.trial, self.draft) = (None, None);
        self.search.clear();
        // Only the header is the same.
        self.motion.forget(|track| match track {
            Track::Over(id) | Track::On(id) => !matches!(id, Id::Place(_) | Id::Undo | Id::Close),
            Track::Pill(row, _) => *row > 0,
            Track::Scroll => true,
            _ => false,
        });
        self.motion.put(Track::Content, 0.0);
        self.ask();
        self.restage(&HashMap::new());
        self.stage.renew(&self.motion);
        self.retype();
        self.lost();
    }

    /// What was pressed moved by itself: another press in the same spot, right
    /// after, is of the same hand and for the same thing.
    fn guard(&mut self) {
        let now = self.motion.now;
        self.guard = self.pointer.map(|at| (at, now + DOUBLE));
    }

    /// Another of the tools.
    pub fn take_up(&mut self, tool: usize) {
        if tool == self.tool {
            return;
        }
        self.tool = tool.min(TOOLS.len() - 1);
        (self.more, self.trial, self.lingers) = (false, None, None);
        self.scroll = 0.0;
        self.motion.forget(|track| match track {
            Track::Over(id) | Track::On(id) => view::of(*id).is_some(),
            Track::Pill(row, _) => *row >= view::ROWS,
            _ => false,
        });
        self.ask();
        self.restage(&HashMap::new());
        self.stage.renew(&self.motion);
    }

    /// Shows the pieces of a group.
    pub fn look_in(&mut self, tab: usize) {
        if tab != self.tab || !self.search.is_empty() {
            self.motion.put(Track::Tiles, 0.0);
        }
        self.tab = tab.min(TABS.len() - 1);
        self.search.clear();
        self.arrange();
    }

    /// Opens the options of a piece, or closes them.
    pub fn enter(&mut self, piece: Option<Piece>) {
        let before = std::mem::replace(&mut self.open, piece);
        (self.pop_scroll, self.draft, self.rest) = (0.0, None, false);
        if let Some(piece) = piece {
            self.root = self.under(piece);
        }
        if piece.is_some() && before != piece {
            let own = self.own;
            self.motion.forget(|track| match track {
                Track::Over(id) | Track::On(id) => view::of(*id).is_some_and(|n| n >= own),
                Track::Pill(row, _) => *row >= view::ROWS + own,
                _ => false,
            });
            self.motion.put(Track::Pop, 0.0);
        }
        // What is tried out of these options is about to be pressed: the prompt
        // does not go back to what it was in between.
        let own = self.own;
        let stays = |id: Id| piece.is_none() && view::of(id).is_some_and(|n| n < own);
        self.trial = self.trial.take().filter(|(id, _)| stays(*id));
        self.ask();
        self.restage(&HashMap::new());
        // Back where one was.
        if let (None, Some(piece)) = (piece, before) {
            self.focus = Some(if self.on(piece) {
                Id::Piece(piece)
            } else {
                Id::Toggle(piece)
            });
        }
        self.lost();
    }

    fn undo(&mut self) {
        let before = self.config().clone();
        if !self.editor.undo() {
            return;
        }
        self.refresh(&HashMap::new());
        self.changed(false, &HashMap::new());
        // What went back has to be seen: the prompt is in every place but one.
        let after = self.config();
        let pieces = |c: &Config| (c.prompt.pieces.clone(), c.prompt.lists.clone());
        let same = pieces(&before) == pieces(after) && before.prompt.own == after.prompt.own;
        let mut places: Vec<(Place, usize)> = describe::settings()
            .filter(|s| describe::get(&before, s.key) != describe::get(after, s.key))
            .map(controls::place_of)
            .collect();
        if !same && self.place == Place::Tools {
            places.push((Place::Prompt, 0));
        }
        let here = |(place, tool): &(Place, usize)| {
            *place == self.place && (*place != Place::Tools || *tool == self.tool)
        };
        if let Some((place, tool)) = places.first().filter(|_| !places.iter().any(here)) {
            let (place, tool) = (*place, *tool);
            self.show(place);
            if place == Place::Tools {
                self.take_up(tool);
            }
        }
    }

    // ------------------------------------------------------------ pointer

    pub fn hover(&self) -> Option<Id> {
        let (x, y) = self.pointer?;
        self.layout.at(x, y).filter(|id| self.enabled(*id))
    }

    pub const fn pointer(&self) -> Option<(f32, f32)> {
        self.pointer
    }

    /// The pointer is over the header, and not over its buttons.
    pub fn on_header(&self) -> bool {
        let (Some((x, y)), bottom) = (self.pointer, self.layout.header.bottom()) else {
            return false;
        };
        y < bottom && self.layout.at(x, y).is_none()
    }

    pub fn cursor(&self) -> Cursor {
        match self.hover() {
            _ if self.drag.is_some() => Cursor::Grabbing,
            Some(Id::Piece(_)) => Cursor::Grab,
            Some(Id::Search | Id::Field(_)) => Cursor::Text,
            Some(_) => Cursor::Hand,
            None => Cursor::Arrow,
        }
    }

    pub fn point(&mut self, x: f32, y: f32) {
        let before = self.hover();
        self.pointer = Some((x, y));
        if self.drag.is_some() {
            self.carry(x, y);
            return;
        }
        if let Some(press) = self.press
            && self.taken(&press, (x, y))
            && let Id::Piece(piece) | Id::Toggle(piece) = press.id
        {
            self.pick_up(piece, press);
            self.carry(x, y);
            return;
        }
        if before != self.hover() {
            self.dirty = true;
            self.try_out();
        } else if self.trial.is_some() {
            self.try_out();
        }
    }

    /// Whether a hand that presses something is taking it away.
    fn taken(&self, press: &Press, (x, y): (f32, f32)) -> bool {
        let far = (x - press.from.0).hypot(y - press.from.1);
        let held = self.motion.now - press.when >= HOLD;
        far > QUICK_HAND || far > DRAG && held
    }

    pub fn leave(&mut self) {
        self.dirty |= self.pointer.is_some();
        self.pointer = None;
        self.press = None;
        self.put_back();
        self.try_out();
    }

    pub fn press(&mut self) -> Reply {
        self.dirty |= self.focus_seen;
        self.focus_seen = false;
        let Some(from) = self.pointer else {
            return Reply::Nothing;
        };
        if let Some(((x, y), until)) = self.guard.take()
            && self.motion.now < until
            && (x - from.0).hypot(y - from.1) < DRAG
        {
            return Reply::Nothing;
        }
        let header = self.on_header();
        let id = self.layout.at(from.0, from.1);
        // Out of the options of a piece, they close, and what is there is
        // pressed. A piece of the prompt opens its own, or closes these.
        let out = self
            .layout
            .pop
            .is_some_and(|pop| !pop.holds(from.0, from.1));
        if out && !header && !matches!(id, Some(Id::Piece(_) | Id::Place(_))) {
            // What was being written there is not lost.
            self.finish_field(Id::Close);
            self.enter(None);
            self.focus = None;
        }
        self.finish_field(id.unwrap_or(Id::Close));
        match id {
            Some(id) => {
                let when = self.motion.now;
                self.press = Some(Press { id, from, when });
                self.focus = Some(id);
                Reply::Nothing
            }
            // Up to the top: a hand that takes a window aims there.
            None if header => Reply::Move,
            None => Reply::Nothing,
        }
    }

    pub fn release(&mut self) -> Reply {
        let press = self.press.take();
        self.dirty = true;
        if self.drag.is_some() {
            self.drop_it();
            return Reply::Nothing;
        }
        let (Some(press), Some((x, y))) = (press, self.pointer) else {
            return Reply::Nothing;
        };
        // On its edge, a hand that shakes goes out of it.
        let far = (x - press.from.0).hypot(y - press.from.1);
        let there = self.layout.rect(press.id).is_some();
        let reply = if self.layout.at(x, y) == Some(press.id) || there && far <= DRAG {
            self.activate(press.id)
        } else {
            Reply::Nothing
        };
        self.try_out();
        reply
    }

    /// The wheel, in logical pixels.
    pub fn wheel(&mut self, by: f32) {
        let over = |rect: Rect| self.pointer.is_some_and(|(x, y)| rect.holds(x, y));
        let before = (self.scroll, self.pop_scroll);
        // Up from wherever it is; down, as far as there is something.
        let to = |now: f32, need: f32| (now + by).clamp(0.0, need.max(now.min(now + by)));
        if self.layout.pop.is_some_and(over) {
            self.pop_scroll = to(self.pop_scroll, self.layout.pop_need);
        } else if self.open.is_none() {
            self.scroll = to(self.scroll, self.layout.need);
        }
        if before != (self.scroll, self.pop_scroll) {
            self.arrange();
            self.try_out();
        }
    }

    // ------------------------------------------------------------ a piece in the hand

    /// Takes a piece from the prompt, or from its box.
    fn pick_up(&mut self, piece: Piece, press: Press) {
        let from = press.from;
        let stage = self.layout.stage;
        let now = self.motion.now;
        // Where it is now, though it was still on its way.
        let at = self.stage.at(SegKey::Piece(piece), now);
        let grab = at.filter(|_| self.on(piece)).map(|(x, y)| {
            let (x, y) = (stage.x + x / self.scale, stage.y + y / self.scale);
            (from.0 - x, from.1 - y)
        });
        let grab = grab.filter(|_| stage.holds(from.0, from.1));
        let grab = grab.unwrap_or((24.0, 12.0));
        // The hand has some of its letters, always.
        let long = self.stage.place(piece);
        let long = long.map_or(48.0, |p| p.2 as f32 / self.scale);
        let near = (grab.0.clamp(-12.0, long + 12.0), grab.1.clamp(-14.0, 40.0));
        let late = |far: f32| {
            let mut tween = Tween::at(-far);
            tween.aim(now, 0.0, if self.motion.still { 0.0 } else { MOVE });
            tween
        };
        let late = (late(grab.0 - near.0), late(grab.1 - near.1));
        self.trial = None;
        if self.open.is_some() {
            self.open = None;
            self.ask();
        }
        let mut lift = Tween::at(if self.motion.still { LIFT } else { 0.0 });
        lift.aim(now, LIFT, MOVE);
        self.lingers = None;
        self.drag = Some(Drag {
            press,
            lift,
            piece,
            grab: near,
            late,
            lines: self.lines(piece),
            to: None,
        });
    }

    /// The rows a piece can be put in, without it.
    fn lines(&self, piece: Piece) -> Vec<Line> {
        let config = menu::put(self.config(), piece, None);
        let cell = self.cell(self.letters);
        let (segs, _) = self.segments(&self.with(&config), cell);
        let stage = self.layout.stage;
        let real = |v: i32| v as f32 / self.scale;
        let x = |seg: &Seg| {
            let long = seg.cells.len() as i32 * cell.width;
            (stage.x + real(seg.x), stage.x + real(seg.x + long))
        };
        let Some(command) = segs.iter().find(|s| s.key == SegKey::Command) else {
            return Vec::new();
        };
        let sides = menu::sides(&config);
        let line = |which: [usize; 2], y: i32, busy: f32| {
            let of = |side: usize| -> Vec<(f32, f32)> {
                let each = sides[side].iter().filter_map(|piece| {
                    let seg = segs.iter().find(|s| s.key == SegKey::Piece(*piece))?;
                    Some(x(seg))
                });
                each.collect()
            };
            let (left, right) = (of(which[0]), of(which[1]));
            let end = left.last().map_or(stage.x + PAD, |p| p.1).max(busy);
            let start = right.first().map_or(stage.right() - PAD, |p| p.0);
            let middles =
                |all: Vec<(f32, f32)>| all.iter().map(|p| f32::midpoint(p.0, p.1)).collect();
            Line {
                middle: stage.y + real(y) + real(cell.height) / 2.0,
                sides: [(which[0], middles(left)), (which[1], middles(right))],
                end,
                start,
            }
        };
        let written = x(command).1;
        if menu::has_sides(&config) == 2 {
            return vec![line([0, 1], command.y, written)];
        }
        let other = match config.prompt.shape().rows {
            Rows::Below => command.y + cell.height,
            _ => command.y - cell.height,
        };
        vec![line([0, 1], other, 0.0), line([2, 3], command.y, written)]
    }

    /// The middle of each row a piece can be put in.
    pub fn landing_rows(&self) -> Vec<f32> {
        let piece = self.config().prompt.wanted().first().copied();
        let lines = self.lines(piece.unwrap_or(Piece::Dir));
        lines.iter().map(|line| line.middle).collect()
    }

    /// The hand is at another point.
    fn carry(&mut self, x: f32, y: f32) {
        let (stage, scale) = (self.layout.stage, self.scale);
        let height = self.stage.cell.map_or(20.0, |c| c.height as f32) / scale;
        let Some(drag) = &self.drag else { return };
        let corner = (x - drag.grab.0, y - drag.grab.1);
        let piece = drag.piece;
        let long = self.stage.place(piece).map_or(80.0, |p| p.2 as f32 / scale);
        let middle = (corner.0 + long / 2.0, corner.1 + height / 2.0);
        let inside = y < stage.bottom() + 10.0;
        let nearest = drag.lines.iter().min_by(|a, b| {
            let far = |line: &Line| (line.middle - middle.1).abs();
            far(a).total_cmp(&far(b))
        });
        let line = nearest;
        let nearest = line.map(|line| line.middle);
        let to = match line.filter(|_| inside) {
            Some(line) => {
                // As soon as it touches what a side has, it is of that side.
                let (left, right) = (corner.0 < line.end, corner.0 + long > line.start);
                let right = if left == right {
                    middle.0 > f32::midpoint(line.end, line.start)
                } else {
                    right
                };
                let (side, others) = &line.sides[usize::from(right)];
                // What is in the way makes room for all of it: at the left it
                // goes from its start on, and at the right up to its end.
                let edge = if side % 2 == 0 {
                    corner.0
                } else {
                    corner.0 + long
                };
                let before = others.iter().filter(|at| **at < edge).count();
                To::Slot(*side, before)
            }
            None => To::Out,
        };
        if let Some(drag) = &mut self.drag
            && drag.to != Some(to)
        {
            drag.to = Some(to);
            self.restage(&HashMap::new());
        }
        // It is over the row it goes to, or under it if there is one over it.
        let still = self.motion.still;
        if let Some(drag) = &mut self.drag {
            let last = drag.lines.iter().map(|l| l.middle).max_by(f32::total_cmp);
            let low = drag.lines.len() > 1 && nearest == last && inside;
            let lift = if low { -LIFT } else { LIFT };
            let long = if still { 0.0 } else { MOVE };
            drag.lift.aim(self.motion.now, lift, long);
        }
        self.follow();
        self.dirty = true;
    }

    /// The piece in the hand is where the hand is.
    fn follow(&mut self) {
        let (Some(drag), Some((x, y))) = (&self.drag, self.pointer) else {
            return;
        };
        let (stage, now) = (self.layout.stage, self.motion.now);
        let late = (drag.late.0.value(now), drag.late.1.value(now));
        let place = (
            (x - drag.grab.0 + late.0 - stage.x) * self.scale,
            (y - drag.grab.1 + late.1 - drag.lift.value(now) - stage.y) * self.scale,
        );
        self.stage.hold(drag.piece, place);
    }

    /// Where the letters of the piece in the hand are, and which.
    pub fn held(&self) -> Option<(Piece, (f32, f32), Vec<Glyph>)> {
        let piece = self.drag.as_ref()?.piece;
        let at = self.stage.at(SegKey::Piece(piece), self.motion.now)?;
        let stage = self.layout.stage;
        let place = (stage.x + at.0 / self.scale, stage.y + at.1 / self.scale);
        let cells = match self.stage.cells(piece) {
            Some(cells) => cells.to_vec(),
            None => read(&self.preview.piece(piece)),
        };
        Some((piece, place, cells))
    }

    /// Where it would land.
    pub fn landing(&self) -> Option<Rect> {
        let drag = self.drag.as_ref()?;
        let (x, y, w) = self.stage.place(drag.piece)?;
        let (stage, height) = (self.layout.stage, self.stage.cell?.height);
        let real = |v: i32| v as f32 / self.scale;
        Some(Rect::new(
            stage.x + real(x),
            stage.y + real(y),
            real(w),
            real(height),
        ))
    }

    /// The hand opens.
    fn drop_it(&mut self) {
        let Some(drag) = self.drag.take() else { return };
        let Some(to) = drag.to else { return };
        let new = menu::put(self.config(), drag.piece, to.slot());
        // It did not go anywhere: it was a click of a hand that shakes.
        let (id, from) = (drag.press.id, drag.press.from);
        let near = self.pointer.is_some_and(|(x, y)| {
            let own = matches!(id, Id::Toggle(_));
            let inside = self.layout.rect(id).is_some_and(|r| r.holds(x, y));
            own && inside || (x - from.0).hypot(y - from.1) < CLICK
        });
        if near && (matches!(id, Id::Toggle(_)) || new == *self.config()) {
            self.restage(&HashMap::new());
            self.activate(id);
            return;
        }
        if to == To::Out {
            let cells = self.preview.piece(drag.piece);
            self.stage.let_fall(drag.piece, read(&cells), &self.motion);
        } else {
            self.stage.let_go(drag.piece, self.motion.now);
        }
        self.take(new, &HashMap::new());
        self.restage(&HashMap::new());
        self.try_out();
    }

    /// The piece in the hand goes back where it was.
    fn put_back(&mut self) {
        if self.drag.take().is_some() {
            self.press = None;
            self.restage(&HashMap::new());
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
                Key::Letter('v' | 'V') if self.writing() => return Reply::Paste,
                Key::Tab => self.next_place(mods.shift),
                _ => {}
            }
            return Reply::Nothing;
        }
        if self.write(key, mods) {
            self.dirty = true;
            return Reply::Nothing;
        }
        match key {
            Key::Escape if self.drag.is_some() => self.put_back(),
            Key::Escape if self.open.is_some() => {
                self.enter(None);
                if let Some(id) = self.focus {
                    self.look_at(id);
                }
            }
            // From where one is to nowhere, and from there out.
            Key::Escape if self.focus == Some(Id::Search) || self.focus_seen => {
                (self.focus, self.focus_seen) = (None, false);
                self.dirty = true;
            }
            Key::Escape => return Reply::Close,
            Key::Tab => self.next_group(mods.shift),
            Key::Space | Key::Enter => {
                if !self.focus_seen {
                    self.look_at(self.focus.unwrap_or(Id::Place(self.place)));
                    return Reply::Nothing;
                }
                if let Some(id) = self.focus {
                    let reply = self.activate(id);
                    // Into what it opened.
                    if let (Id::Piece(piece), Some(open)) = (id, self.open)
                        && piece == open
                    {
                        self.next_group(false);
                    }
                    return reply;
                }
            }
            Key::Backspace | Key::Delete => {
                if let (Some(Id::Piece(piece)), true) = (self.focus, self.focus_seen) {
                    let next = self.beside(piece);
                    let new = menu::put(self.config(), piece, None);
                    self.take(new, &HashMap::new());
                    if let Some(next) = next {
                        self.look_at(Id::Piece(next));
                    }
                } else if self.open.is_some() {
                    self.enter(None);
                }
            }
            Key::Left | Key::Right | Key::Up | Key::Down => match self.focus {
                Some(Id::Piece(piece)) if self.focus_seen => self.move_piece(piece, key),
                _ => self.arrow(key),
            },
            Key::Letter(_) => {}
        }
        Reply::Nothing
    }

    /// The keys that write, where something is being written. In the prompt any
    /// letter starts looking for a piece.
    fn write(&mut self, key: Key, mods: Mods) -> bool {
        if mods.alt {
            return false;
        }
        if let Some((n, text)) = &mut self.draft {
            let n = *n;
            let key = match key {
                Key::Space => Key::Letter(' '),
                key => key,
            };
            match key {
                Key::Letter(c) => {
                    let text = text.clone() + c.encode_utf8(&mut [0; 4]);
                    if self.fits(n, &text) {
                        self.draft = Some((n, text));
                    }
                }
                Key::Backspace => {
                    text.pop();
                }
                Key::Escape => self.draft = None,
                Key::Enter => self.finish_field(Id::Close),
                _ => {
                    self.finish_field(Id::Close);
                    self.focus = Some(Id::Field(n));
                    return false;
                }
            }
            return true;
        }
        if self.place != Place::Prompt || self.open.is_some() || self.drag.is_some() {
            // A field that has the mark takes what is written at once.
            if let (Key::Letter(c), Some(Id::Field(n)), true) = (key, self.focus, self.focus_seen) {
                self.draft = Some((n, String::new()));
                return self.write(Key::Letter(c), mods);
            }
            return false;
        }
        if let (Key::Letter(c), Some(Id::Field(n)), true) = (key, self.focus, self.focus_seen) {
            self.draft = Some((n, String::new()));
            return self.write(Key::Letter(c), mods);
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
                if let Some(first) = self.tiles.first() {
                    self.look_at(Id::Toggle(*first));
                }
                return true;
            }
            _ => return false,
        }
        self.scroll = 0.0;
        self.arrange();
        self.look_at(Id::Search);
        true
    }

    /// Something is being written.
    fn writing(&self) -> bool {
        self.draft.is_some() || self.focus == Some(Id::Search)
    }

    /// Whether a field takes a text: what does not fit is not written, and
    /// nobody has to be told later.
    fn fits(&self, n: usize, text: &str) -> bool {
        let text = text.trim();
        let Some(control) = self.controls.get(n) else {
            return false;
        };
        text.is_empty() || describe::set(self.config(), &control.ask.key, text).is_ok()
    }

    /// What was in the clipboard, where one is writing: as much as fits.
    pub fn paste(&mut self, text: &str) {
        let text = text.lines().next().unwrap_or_default();
        let good = |c: &char| !c.is_control();
        for c in text.chars().filter(good).take(80) {
            let mods = Mods::default();
            self.write(Key::Letter(c), mods);
        }
        self.dirty = true;
        self.try_out();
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
        self.dirty = true;
        let Some(control) = self.controls.get(n) else {
            return;
        };
        let text = text.trim();
        let same = matches!(&control.ask.takes, What::Text(now) if now == text);
        if same {
            return;
        }
        let two = controls::needs_two(&control.ask.key);
        let Some(new) = self.written(n, text) else {
            return;
        };
        if two {
            self.proof = Some(self.motion.now + PROOF);
        }
        self.take(new, &HashMap::new());
    }

    /// The settings as if nobody had written anything in a field.
    fn without(&self, key: &str) -> Config {
        if key.starts_with("piece.") {
            return describe::unset(self.config(), key);
        }
        describe::set(self.config(), key, "auto").unwrap_or_else(|_| self.config().clone())
    }

    fn next_place(&mut self, back: bool) {
        let at = PLACES.iter().position(|p| *p == self.place).unwrap_or(0);
        let step = if back { PLACES.len() - 1 } else { 1 };
        let place = PLACES[(at + step) % PLACES.len()];
        self.show(place);
        self.focus = self.focus.map(|_| Id::Place(place));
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
        let pop = self
            .layout
            .target(id)
            .is_some_and(|t| t.layer == Layer::Pop);
        let now = if pop {
            &mut self.pop_scroll
        } else {
            &mut self.scroll
        };
        if to != *now && !matches!(id, Id::Off(_) | Id::Own(_)) {
            *now = to;
            self.arrange();
        }
        self.dirty = true;
    }

    /// What the keyboard goes through: with the options of a piece open, only
    /// them.
    fn stops(&self) -> Vec<Target> {
        let open = self.layout.pop.is_some();
        let here = |t: &&Target| open == (t.layer == Layer::Pop) && self.enabled(t.id);
        self.layout.targets.iter().filter(here).copied().collect()
    }

    fn next_group(&mut self, back: bool) {
        let stops = self.stops();
        let mut groups: Vec<usize> = Vec::new();
        for stop in &stops {
            if !groups.contains(&stop.group) {
                groups.push(stop.group);
            }
        }
        if groups.is_empty() {
            return;
        }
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
        // Of a row where one is chosen, that one.
        let one = |id: Id| matches!(id, Id::Choice(..) | Id::Place(_) | Id::Tab(_));
        let chosen = inside.find(|t| one(t.id) && self.chosen(t.id));
        if let Some(id) = chosen.map(|t| t.id).or(first) {
            self.look_at(id);
        }
    }

    /// To the closest one of the same group in that direction. Up and down, out
    /// of the group too.
    fn arrow(&mut self, key: Key) {
        let now = self.focus.filter(|_| self.focus_seen);
        let Some(now) = now.and_then(|id| self.layout.target(id)).copied() else {
            self.look_at(self.focus.unwrap_or(Id::Place(self.place)));
            return;
        };
        let stops = self.stops();
        let group: Vec<&Target> = stops.iter().filter(|t| t.group == now.group).collect();
        let (x, y) = now.rect.center();
        let ahead = |t: &&&Target| {
            let (tx, ty) = t.rect.center();
            let (dx, dy) = (tx - x, ty - y);
            match key {
                Key::Left => dx < -1.0 && dy.abs() < layout::ROW / 2.0,
                Key::Right => dx > 1.0 && dy.abs() < layout::ROW / 2.0,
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
        match (next, key) {
            (Some(id), _) => self.look_at(id),
            (None, Key::Up) => self.next_group(true),
            (None, Key::Down) => self.next_group(false),
            _ => {}
        }
    }

    /// Left and right in its side and to the other one; up and down, to the
    /// other row when there are two.
    fn move_piece(&mut self, piece: Piece, key: Key) {
        let sides = menu::sides(self.config());
        let count = menu::has_sides(self.config());
        let Some(side) = sides.iter().position(|s| s.contains(&piece)) else {
            return;
        };
        let at = sides[side].iter().position(|p| *p == piece).unwrap_or(0);
        let right = side % 2 == 1;
        let to = match key {
            Key::Left if at > 0 => (side, at - 1),
            Key::Left if right => (side - 1, usize::MAX),
            Key::Right if at + 1 < sides[side].len() => (side, at + 1),
            Key::Right if !right => (side + 1, 0),
            Key::Down if side + 2 < count => (side + 2, usize::MAX),
            Key::Up if side >= 2 => (side - 2, usize::MAX),
            Key::Up | Key::Down => return self.next_group(key == Key::Up),
            _ => return,
        };
        let new = menu::put(self.config(), piece, Some(to));
        self.take(new, &HashMap::new());
        self.look_at(Id::Piece(piece));
    }

    // ------------------------------------------------------------ drawing

    /// Whether something is of the detail that was asked for, of the place or of
    /// the piece that is open.
    pub fn detail(&self, n: usize) -> bool {
        if n < self.own {
            n >= self.first
        } else {
            n >= self.own + self.main
        }
    }

    /// How far what moves still is from where it goes: the content of the
    /// place, and the options of a piece.
    pub fn slide(&mut self) -> f32 {
        let now = self.motion.to(Track::Scroll, self.scroll, 0.12);
        self.scroll - now
    }

    /// Draws the window whole in a buffer of `wide` pixels a row, blue first.
    /// `origin` is where it starts in it: nothing around it is touched.
    pub fn draw(&mut self, pixels: &mut [u8], wide: u32, origin: (i32, i32), frame: Frame) {
        let tall = (self.size.1 * self.scale).round() as u32;
        let across = (self.size.0 * self.scale).round();
        let row = wide as usize * 4;
        // Only its own rows.
        let from = origin.1 as usize * row;
        let rows = pixels.get_mut(from..from + tall as usize * row);
        let map = rows.and_then(|rows| PixmapMut::from_bytes(rows, wide, tall));
        if let Some(map) = map {
            let mut canvas = Canvas::new(map, self.scale, (origin.0, 0));
            let whole = Rect::new(0.0, 0.0, across / self.scale, self.size.1);
            canvas.within(&whole, |canvas| view::draw(self, canvas, frame));
        }
        self.written = self.typed();
        self.moving = self.busy();
        self.motion.sweep();
        self.stage.sweep(self.motion.now);
        self.dirty = false;
    }

    /// The names of the groups of pieces, or of the tools.
    pub fn tabs(&self) -> Vec<&'static str> {
        match self.place {
            Place::Prompt => TABS.iter().map(|t| in_ours(t.0)).collect(),
            Place::Tools => TOOLS.iter().map(|t| in_ours(*t)).collect(),
            _ => Vec::new(),
        }
    }
}

/// For something that is under the pointer.
pub const HOVER: f32 = QUICK;
