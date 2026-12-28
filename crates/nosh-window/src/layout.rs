//! Where everything goes, in logical pixels. Nothing is drawn in this file, so
//! that a test can measure it, and it names no setting: what there is comes
//! from [`Plan`].
//!
//! Over everything, the places and the terminal. Under it, what the place has,
//! which moves if it does not fit; and over that, the options of a piece when
//! it is open.

use crate::canvas::Rect;
use nosh_config::section::Piece;

/// The air at the sides of the window.
pub const EDGE: f32 = 16.0;
/// How tall is nearly everything that can be pressed.
pub const ROW: f32 = 48.0;
/// The least it can be, either way.
pub const LEAST: f32 = 44.0;
pub const GAP: f32 = 8.0;
const HEADER: f32 = 64.0;
const TILE: f32 = 64.0;
const CARD: f32 = 76.0;
/// A switch with its name, and the least it takes across.
const CELL: f32 = 56.0;
const CELL_WIDE: f32 = 236.0;
/// From the end of it to what takes a switch back.
const BACK: f32 = 112.0;
/// The least a field needs to be written in.
const FIELD: f32 = 104.0;
/// The column of the names in the options of a piece.
const NAMES_POP: f32 = 142.0;
const POP: f32 = 500.0;
const POP_PAD: f32 = 16.0;
/// What there is for the answers in the options of a piece.
pub const POP_ROOM: f32 = POP - 2.0 * POP_PAD - NAMES_POP;
/// Under this width the places are only their drawings.
const WIDE: f32 = 700.0;

pub const SIZE: (f32, f32) = (1100.0, 820.0);
pub const LEAST_SIZE: (f32, f32) = (480.0, 480.0);

/// The four places of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Place {
    Prompt,
    Colors,
    Commands,
    Tools,
}

pub const PLACES: [Place; 4] = [Place::Prompt, Place::Colors, Place::Commands, Place::Tools];

/// Something that can be pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Id {
    Place(Place),
    Undo,
    Close,
    /// In the prompt itself: it can be taken elsewhere, and pressing it opens
    /// its options.
    Piece(Piece),
    /// Its box, which turns it on and off.
    Toggle(Piece),
    /// A group of pieces, or one of the tools.
    Tab(usize),
    Search,
    /// Forgets what is looked for.
    Clear,
    /// Of what there is to choose, which one, and which of its answers.
    Choice(usize, usize),
    Switch(usize),
    /// Takes back what a switch says, for the program to do as it does.
    Auto(usize),
    Field(usize),
    /// The number of one of them, down and up.
    Less(usize),
    Bigger(usize),
    More,
    Reset,
    /// In the options of a piece: turns it off, forgets what is its own, and
    /// shows the rest of them.
    Off(Piece),
    Own(Piece),
    Rest,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Fixed,
    Stage,
    Content,
    Pop,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub id: Id,
    pub rect: Rect,
    /// The ones the arrows go through; Tab goes from one group to the next.
    pub group: usize,
    pub layer: Layer,
}

/// How something to choose is laid out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Look {
    Chips,
    /// Circles of a color.
    Dots,
    /// Boxes in columns: a palette in each one.
    Cards,
    /// The same with its name over them: a few rows of a terminal in each one.
    Samples,
    /// The same, for a command in each one.
    Lines,
    Switch,
    /// A box with a name and a switch, one after another in columns.
    Cell,
    /// A row of its own, with its switch at the end.
    Wide,
    Field,
    Number,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Spec {
    pub look: Look,
    /// How long its name is. 0: it has none.
    pub title: f32,
    /// How long each answer is.
    pub widths: Vec<f32>,
    /// It goes in the same row as the one before, if there is room.
    pub joined: bool,
    /// Of a switch: what it says can be taken back.
    pub auto: bool,
    pub said: bool,
}

/// The options of a piece, and the point they come from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pop {
    pub piece: Piece,
    pub from: (f32, f32),
    pub scroll: f32,
    /// How many are seen at once, and whether the rest are.
    pub first: usize,
    pub more: bool,
}

/// What goes under the terminal before what there is to choose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Search {
    /// There is nothing to look for.
    None,
    Empty,
    /// Something is written in it.
    Full,
}

pub struct Plan<'a> {
    pub size: (f32, f32),
    /// How long the name of each place is.
    pub places: [f32; 4],
    pub stage: f32,
    pub scroll: f32,
    /// How long the name of each group is.
    pub tabs: &'a [f32],
    pub search: Search,
    pub tiles: &'a [Piece],
    /// How many boxes there is room for, though there are less now.
    pub room: usize,
    pub specs: &'a [Spec],
    /// How long the longest of their names is.
    pub names: f32,
    /// How many are seen without asking for more, and how many are of the
    /// place: the rest are of the piece that is open.
    pub first: usize,
    pub own: usize,
    pub more: bool,
    /// How long are the two buttons under it all.
    pub buttons: [f32; 2],
    pub pop: Option<Pop>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    pub header: Rect,
    pub stage: Rect,
    /// Where the content is seen.
    pub view: Rect,
    /// In the order of the keyboard.
    pub targets: Vec<Target>,
    /// The name of what there is to choose: where it starts, and its middle.
    pub names: Vec<(usize, (f32, f32))>,
    pub scroll: f32,
    /// How far the content can move. If there is less of it than before, it
    /// stays where it was: nothing goes from under the pointer.
    pub reach: f32,
    /// And how far it has to.
    pub need: f32,
    pub pop: Option<Rect>,
    /// Under the name of the piece.
    pub pop_view: Rect,
    pub pop_scroll: f32,
    pub pop_reach: f32,
    pub pop_need: f32,
    /// The places are written.
    pub wide: bool,
}

/// The groups that are always there; each thing to choose has one more.
const PLACE_GROUP: usize = 0;
const TAB_GROUP: usize = 1;
const SEARCH_GROUP: usize = 2;
const TILE_GROUP: usize = 3;
const MORE_GROUP: usize = 4;
const RESET_GROUP: usize = 5;
const BUTTON_GROUP: usize = 6;
const POP_GROUP: usize = 7;
const REST_GROUP: usize = 8;
const PIECE_GROUP: usize = 100;
const SPEC_GROUP: usize = 200;

/// Puts one thing after another, in rows.
struct Flow<'a> {
    out: &'a mut Vec<Target>,
    names: &'a mut Vec<(usize, (f32, f32))>,
    layer: Layer,
    left: f32,
    right: f32,
    column: f32,
    /// Between two rows of different things.
    air: f32,
    x: f32,
    y: f32,
    /// How tall is what the row has already.
    tall: f32,
    /// How many boxes with a switch are in it.
    cells: usize,
}

impl Flow<'_> {
    fn open(&self) -> bool {
        self.tall > 0.0
    }

    fn next_row(&mut self, x: f32) {
        if self.open() {
            self.y += self.tall + GAP;
        }
        self.x = x;
        (self.tall, self.cells) = (0.0, 0);
    }

    fn put(&mut self, id: Id, group: usize, width: f32, height: f32) {
        let rect = Rect::new(self.x, self.y, width, height);
        self.out.push(Target {
            id,
            rect,
            group,
            layer: self.layer,
        });
        self.x += width + GAP;
        self.tall = self.tall.max(height);
    }

    /// As many columns as fit, and how long each one is.
    fn columns(&self, least: f32) -> (usize, f32) {
        let room = self.right - self.left;
        let count = ((room + GAP) / (least + GAP)).floor().max(1.0);
        (count as usize, (room - GAP * (count - 1.0)) / count)
    }

    fn cell(&mut self, n: usize, spec: &Spec) {
        let (count, width) = self.columns(CELL_WIDE);
        if self.cells == 0 || self.cells == count {
            if self.open() && self.cells == 0 {
                self.y += self.air;
            }
            self.next_row(self.left);
        }
        self.x = self.left + self.cells as f32 * (width + GAP);
        self.cells += 1;
        let group = SPEC_GROUP;
        // What takes it back is inside of it, before its switch.
        if spec.auto && spec.said {
            let x = self.x + width - BACK;
            self.out.push(Target {
                id: Id::Auto(n),
                rect: Rect::new(x, self.y, ROW, CELL),
                group,
                layer: self.layer,
            });
        }
        self.put(Id::Switch(n), group, width, CELL);
    }

    fn spec(&mut self, n: usize, spec: &Spec) {
        if spec.look == Look::Cell {
            self.cell(n, spec);
            return;
        }
        let group = SPEC_GROUP + 1 + n;
        let room = self.right - self.left;
        let least = if spec.look == Look::Field { FIELD } else { ROW };
        let long: f32 = spec.widths.iter().map(|w| w + GAP).sum::<f32>() - GAP;
        let fits = spec.joined && self.open() && self.x + long.max(least) <= self.right;
        let mut from = self.left + if spec.joined { self.column } else { 0.0 };
        if fits {
            from = self.x;
        } else {
            if self.open() {
                self.y += self.air;
            }
            self.next_row(from);
            match spec.look {
                Look::Wide => {}
                Look::Samples => {
                    self.name(n, self.left, 24.0);
                    self.y += 28.0;
                }
                _ if spec.title > 0.0 => {
                    self.name(n, self.left, ROW);
                    from = self.left + self.column.max(spec.title + 12.0);
                    // In little room, its answers go under its name.
                    if room - (from - self.left) < 150.0 {
                        self.y += 26.0;
                        from = self.left;
                    }
                    self.x = from;
                }
                _ => {}
            }
        }
        match spec.look {
            Look::Chips | Look::Dots => {
                for (at, width) in spec.widths.iter().enumerate() {
                    let width = width.min(self.right - from);
                    if self.x + width > self.right + 0.5 {
                        self.next_row(from);
                    }
                    self.put(Id::Choice(n, at), group, width, ROW);
                    if spec.look == Look::Dots {
                        self.x -= GAP - 1.0;
                    }
                }
                if spec.look == Look::Dots {
                    self.x += 2.0 * GAP;
                }
            }
            Look::Cards | Look::Lines | Look::Samples => {
                let (least, height) = match spec.look {
                    Look::Cards => (176.0, CARD),
                    Look::Samples => (232.0, CARD),
                    _ => (430.0, 52.0),
                };
                let (count, width) = self.columns(least);
                for at in 0..spec.widths.len() {
                    let column = at % count;
                    if column == 0 {
                        self.next_row(self.left);
                    }
                    self.x = self.left + column as f32 * (width + GAP);
                    self.put(Id::Choice(n, at), group, width, height);
                }
            }
            Look::Switch => {
                let width = spec.widths.first().copied().unwrap_or(ROW);
                self.put(Id::Switch(n), group, width, ROW);
            }
            Look::Wide => {
                self.name(n, self.left, ROW);
                self.put(Id::Switch(n), group, room, ROW);
            }
            Look::Field => {
                // What one writes to be read has the whole row; a sign does not
                // need it.
                let alone = self.layer == Layer::Pop && !spec.joined;
                let most = if alone { f32::MAX } else { 150.0 };
                let width = (self.right - self.x).min(most);
                self.put(Id::Field(n), group, width, ROW);
            }
            Look::Number => {
                self.put(Id::Less(n), group, ROW, ROW);
                self.x += ROW;
                self.put(Id::Bigger(n), group, ROW, ROW);
            }
            Look::Cell => {}
        }
    }

    fn name(&mut self, n: usize, x: f32, tall: f32) {
        self.names.push((n, (x, self.y + tall / 2.0)));
    }

    /// A button in a row of its own.
    fn button(&mut self, id: Id, group: usize, width: f32) {
        self.next_row(self.left);
        self.y += 2.0 * self.air;
        self.put(id, group, width, ROW);
    }

    fn end(&self) -> f32 {
        self.y + self.tall
    }
}

pub fn layout(plan: &Plan<'_>) -> Layout {
    let (w, h) = plan.size;
    let mut out = Layout {
        header: Rect::new(0.0, 0.0, w, HEADER),
        wide: w >= WIDE,
        ..Layout::default()
    };
    let inside = (w - 2.0 * EDGE).max(1.0);
    let fixed = |id, rect, group| Target {
        id,
        rect,
        group,
        layer: Layer::Fixed,
    };
    let top = (HEADER - ROW) / 2.0;
    let mut x = if w >= 560.0 { 122.0 } else { 58.0 };
    for (place, name) in PLACES.iter().zip(plan.places) {
        let width = if out.wide { name + 50.0 } else { ROW + 8.0 };
        let rect = Rect::new(x, top, width, ROW);
        out.targets
            .push(fixed(Id::Place(*place), rect, PLACE_GROUP));
        x += width + 2.0;
    }

    let tall = plan.stage.min(h - HEADER).max(1.0);
    out.stage = Rect::new(EDGE, HEADER, inside, tall);
    let start = out.stage.bottom() + 12.0;
    out.view = Rect::new(0.0, start, w, (h - start).max(0.0));

    let mut content = Vec::new();
    let mut names = Vec::new();
    let y = pieces(plan, &mut content, (EDGE, inside), start);
    let mut flow = Flow {
        out: &mut content,
        names: &mut names,
        layer: Layer::Content,
        left: EDGE,
        right: EDGE + inside,
        column: plan.names,
        air: 3.0,
        x: EDGE,
        y,
        tall: 0.0,
        cells: 0,
    };
    for (n, spec) in plan.specs.iter().enumerate().take(plan.first) {
        flow.spec(n, spec);
    }
    // The button is where the detail starts, and the detail under it.
    let detail = plan.first < plan.own;
    if detail {
        flow.button(Id::More, MORE_GROUP, plan.buttons[0]);
    }
    if detail && plan.more {
        let rest = plan.specs.iter().enumerate().take(plan.own);
        for (n, spec) in rest.skip(plan.first) {
            flow.spec(n, spec);
        }
    }
    if !detail || plan.more {
        flow.button(Id::Reset, RESET_GROUP, plan.buttons[1]);
    }
    let end = flow.end() + EDGE;
    out.need = (end - h).max(0.0);
    out.scroll = plan.scroll.max(0.0);
    out.reach = out.need.max(out.scroll);
    for target in &mut content {
        target.rect.y -= out.scroll;
    }
    for name in &mut names {
        name.1.1 -= out.scroll;
    }
    out.targets.extend(content);
    out.names = names;

    for (n, id) in [Id::Close, Id::Undo].into_iter().enumerate() {
        let x = w - EDGE - ROW - n as f32 * (ROW + GAP);
        let rect = Rect::new(x.max(0.0), top, ROW, ROW);
        out.targets.push(fixed(id, rect, BUTTON_GROUP));
    }
    if let Some(pop) = plan.pop {
        options(plan, pop, &mut out);
    }
    out
}

/// The groups, the search, and a box for each piece.
fn pieces(plan: &Plan<'_>, out: &mut Vec<Target>, (left, width): (f32, f32), top: f32) -> f32 {
    if plan.tabs.is_empty() {
        return top;
    }
    let mut push = |id, rect, group| {
        out.push(Target {
            id,
            rect,
            group,
            layer: Layer::Content,
        });
    };
    let right = left + width;
    let (mut x, mut y) = (left, top);
    for (n, name) in plan.tabs.iter().enumerate() {
        let long = name + 28.0;
        if x + long > right && x > left {
            (x, y) = (left, y + ROW);
        }
        push(Id::Tab(n), Rect::new(x, y, long, ROW), TAB_GROUP);
        x += long + 2.0;
    }
    if plan.search == Search::None {
        return y + ROW + GAP;
    }
    let mut search = if right - x >= 170.0 {
        let long = (right - x - GAP).min(240.0);
        Rect::new(right - long, y, long, ROW)
    } else {
        y += ROW + 4.0;
        Rect::new(left, y, width, ROW)
    };
    if plan.search == Search::Full {
        search.w -= ROW;
        let clear = Rect::new(search.right(), y, ROW, ROW);
        push(Id::Search, search, SEARCH_GROUP);
        push(Id::Clear, clear, SEARCH_GROUP);
    } else {
        push(Id::Search, search, SEARCH_GROUP);
    }
    y += ROW + GAP;
    let count = match width {
        w if w >= 900.0 => 4,
        w if w >= 660.0 => 3,
        w if w >= 440.0 => 2,
        _ => 1,
    };
    let each = (width - GAP * (count - 1) as f32) / count as f32;
    for (n, piece) in plan.tiles.iter().enumerate() {
        let (row, column) = ((n / count) as f32, (n % count) as f32);
        let rect = Rect::new(
            left + column * (each + GAP),
            y + row * (TILE + GAP),
            each,
            TILE,
        );
        push(Id::Toggle(*piece), rect, TILE_GROUP);
    }
    // With nothing found, the room of a row.
    let rows = plan.tiles.len().max(plan.room).div_ceil(count).max(1);
    y + rows as f32 * (TILE + GAP) + 14.0
}

/// The box with the options of a piece, under it.
fn options(plan: &Plan<'_>, pop: Pop, out: &mut Layout) {
    let (w, h) = plan.size;
    let width = POP.min(w - 2.0 * EDGE);
    let x = (pop.from.0 - width / 2.0).clamp(EDGE, (w - EDGE - width).max(EDGE));
    let y = pop.from.1.min((h - 200.0).max(0.0));
    let mut targets = Vec::new();
    let mut names = Vec::new();
    let head = ROW + 2.0 * 8.0;
    let mut flow = Flow {
        out: &mut targets,
        names: &mut names,
        layer: Layer::Pop,
        left: x + POP_PAD,
        right: x + width - POP_PAD,
        column: NAMES_POP,
        air: 0.0,
        x: x + POP_PAD,
        y: y + head,
        tall: 0.0,
        cells: 0,
    };
    let mine = plan.specs.iter().enumerate().skip(plan.own);
    let first = plan.own + pop.first;
    for (n, spec) in mine.clone().take(pop.first) {
        flow.spec(n, spec);
    }
    if first < plan.specs.len() {
        flow.button(Id::Rest, REST_GROUP, plan.buttons[0]);
        if pop.more {
            for (n, spec) in mine.skip(pop.first) {
                flow.spec(n, spec);
            }
        }
    }
    let whole = flow.end() + 12.0 - y;
    let tall = whole.min(h - y - 12.0).max(1.0);
    out.pop_need = (whole - tall).max(0.0);
    out.pop_scroll = pop.scroll.max(0.0);
    out.pop_reach = out.pop_need.max(out.pop_scroll);
    let rect = Rect::new(x, y, width, tall);
    out.pop = Some(rect);
    out.pop_view = Rect::new(x, y + head, width, (tall - head).max(0.0));
    for target in &mut targets {
        target.rect.y -= out.pop_scroll;
    }
    for name in &mut names {
        name.1.1 -= out.pop_scroll;
    }
    let button = |id, at: f32, width: f32| Target {
        id,
        rect: Rect::new(rect.right() - 12.0 - at, y + 8.0, width, ROW),
        group: POP_GROUP,
        layer: Layer::Pop,
    };
    out.targets
        .push(button(Id::Own(pop.piece), 68.0 + ROW + 4.0, ROW));
    out.targets.push(button(Id::Off(pop.piece), 68.0, 68.0));
    out.targets.extend(targets);
    out.names.extend(names);
}

/// A row of the prompt: its pieces from left to right, with where each one
/// starts and ends, and the top and the bottom of it.
pub type Pieces = (Vec<(Piece, f32, f32)>, f32, f32);

/// Where each piece of the prompt can be taken from: as wide and as tall as a
/// finger, whatever its letters are, without going over the one beside it.
pub fn grips(rows: &[Pieces], within: &Rect) -> Vec<(Piece, Rect)> {
    const AIR: f32 = 10.0;
    let mut out = Vec::new();
    let busy: Vec<_> = rows.iter().filter(|r| !r.0.is_empty()).collect();
    for (n, (pieces, top, bottom)) in busy.iter().enumerate() {
        // Between two rows, half for each; out of them there is room.
        let middle = |a: &(Vec<_>, f32, f32), b: &(Vec<_>, f32, f32)| f32::midpoint(a.2, b.1);
        let before = n.checked_sub(1).map(|n| middle(busy[n], busy[n + 1]));
        let after = busy.get(n + 1).map(|next| middle(busy[n], next));
        let (up, down) = match (before, after) {
            (None, None) => {
                let half = ((bottom - top) / 2.0 + 13.0).max(ROW / 2.0);
                let center = f32::midpoint(*top, *bottom);
                (center - half, center + half)
            }
            (None, Some(down)) => ((top - 13.0).min(down - ROW), down),
            (Some(up), None) => (up, (bottom + 13.0).max(up + ROW)),
            (Some(up), Some(down)) => (up, down.max(up + LEAST)),
        };
        // The line between two pieces, moved until all of them have room.
        let mut edges: Vec<f32> = Vec::new();
        for (at, (_, start, end)) in pieces.iter().enumerate() {
            let own = (start - AIR).min(f32::midpoint(*start, *end) - ROW / 2.0);
            let edge = match at.checked_sub(1).map(|n| pieces[n].2) {
                // Far from the one before, it is its own.
                Some(last) if start - last > 2.0 * AIR => own.max(last + AIR),
                Some(last) => f32::midpoint(last, *start),
                None => own,
            };
            edges.push(edge);
        }
        let ends: Vec<f32> = pieces
            .iter()
            .enumerate()
            .map(|(at, (_, start, end))| {
                let own = (end + AIR).max(f32::midpoint(*start, *end) + ROW / 2.0);
                edges.get(at + 1).map_or(own, |next| own.min(*next))
            })
            .collect();
        let mut boxes: Vec<(f32, f32)> = edges.into_iter().zip(ends).collect();
        // To the right, and what does not fit in the terminal, back.
        let (first, last) = (within.x, within.right());
        let mut from = first;
        for (start, end) in &mut boxes {
            *start = start.max(from);
            *end = end.max(*start + LEAST);
            from = *end;
        }
        let mut to = last;
        for (start, end) in boxes.iter_mut().rev() {
            *end = end.min(to);
            *start = start.min(*end - LEAST);
            to = *start;
        }
        for ((piece, ..), (start, end)) in pieces.iter().zip(boxes) {
            out.push((*piece, Rect::new(start, up, end - start, down - up)));
        }
    }
    out
}

impl Layout {
    pub fn target(&self, id: Id) -> Option<&Target> {
        self.targets.iter().find(|t| t.id == id)
    }

    pub fn rect(&self, id: Id) -> Option<Rect> {
        self.target(id).map(|t| t.rect)
    }

    /// The pieces of the prompt go after the places, for the keyboard.
    pub fn set_pieces(&mut self, pieces: &[(Piece, Rect)]) {
        self.targets.retain(|t| t.layer != Layer::Stage);
        let at = PLACES.len().min(self.targets.len());
        let each = pieces.iter().enumerate().map(|(n, (piece, rect))| Target {
            id: Id::Piece(*piece),
            rect: *rect,
            group: PIECE_GROUP + n,
            layer: Layer::Stage,
        });
        self.targets.splice(at..at, each);
    }

    /// What is under a point. What is open is over everything else.
    pub fn at(&self, x: f32, y: f32) -> Option<Id> {
        let over = |layer: Layer| {
            let all = self.targets.iter().filter(move |t| t.layer == layer);
            all.filter(|t| t.rect.holds(x, y)).map(|t| t.id).next()
        };
        if self.pop.is_some_and(|pop| pop.holds(x, y)) {
            let id = over(Layer::Pop)?;
            let fixed = matches!(id, Id::Off(_) | Id::Own(_));
            return (fixed || self.pop_view.holds(x, y)).then_some(id);
        }
        over(Layer::Fixed)
            .or_else(|| over(Layer::Stage))
            .or_else(|| over(Layer::Content).filter(|_| self.view.holds(x, y)))
    }

    /// How far the content has to go for one of its things to be seen whole.
    pub fn scroll_to(&self, id: Id) -> f32 {
        let Some(target) = self.target(id) else {
            return self.scroll;
        };
        let (view, now, reach) = match target.layer {
            Layer::Content => (self.view, self.scroll, self.reach),
            Layer::Pop if !matches!(id, Id::Off(_) | Id::Own(_)) => {
                (self.pop_view, self.pop_scroll, self.pop_reach)
            }
            _ => return self.scroll,
        };
        let rect = target.rect;
        let to = if rect.y < view.y + 4.0 {
            now - (view.y + 4.0 - rect.y)
        } else if rect.bottom() > view.bottom() - EDGE {
            now + rect.bottom() - (view.bottom() - EDGE)
        } else {
            now
        };
        to.clamp(0.0, reach)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxes(pieces: &[(f32, f32)]) -> Vec<Rect> {
        let names = [
            Piece::Dir,
            Piece::Git,
            Piece::Vpn,
            Piece::Time,
            Piece::Target,
        ];
        let row = names.into_iter().zip(pieces).map(|(p, (a, b))| (p, *a, *b));
        let within = Rect::new(16.0, 68.0, 600.0, 160.0);
        let all = grips(&[(row.collect(), 130.0, 156.0)], &within);
        all.into_iter().map(|g| g.1).collect()
    }

    #[test]
    fn a_small_piece_is_as_big_as_a_finger() {
        for pieces in [
            &[(30.0, 40.0)][..],
            &[(30.0, 40.0), (50.0, 60.0), (70.0, 80.0)],
            &[(20.0, 200.0), (211.0, 222.0), (233.0, 400.0)],
            &[(560.0, 570.0), (580.0, 590.0), (600.0, 610.0)],
        ] {
            let all = boxes(pieces);
            for rect in &all {
                assert!(rect.w >= LEAST && rect.h >= LEAST, "{rect:?}");
                assert!(rect.x >= 16.0 && rect.right() <= 616.0, "{rect:?}");
            }
            for (n, one) in all.iter().enumerate() {
                assert!(!all[..n].iter().any(|other| one.meets(other)), "{all:?}");
            }
        }
        // One that is long is taken from any part of it.
        assert!(boxes(&[(20.0, 200.0), (211.0, 380.0)])[0].holds(190.0, 140.0));
    }

    #[test]
    fn two_rows_share_the_room_between_them() {
        let within = Rect::new(16.0, 68.0, 600.0, 160.0);
        let rows = [
            (vec![(Piece::Dir, 30.0, 90.0)], 120.0, 146.0),
            (vec![(Piece::Vpn, 30.0, 90.0)], 146.0, 172.0),
        ];
        let all = grips(&rows, &within);
        assert!(!all[0].1.meets(&all[1].1));
        assert!(all.iter().all(|(_, rect)| rect.h >= LEAST));
    }
}
