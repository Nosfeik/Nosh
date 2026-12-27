//! Where everything goes, in logical pixels. Nothing is drawn in this file, so
//! that a test can measure it, and it names no setting: what there is comes
//! from the description.
//!
//! At the left, the parts. Over the rest, the terminal, as wide as it can be:
//! what a prompt has at its left and at its right is over the two lists the
//! pieces are in. Under it, what the part has to choose, which moves if it does
//! not fit.

use crate::canvas::Rect;
use nosh_config::describe::{Part, Shown};
use nosh_config::section::Piece;

/// The border of the window and the air inside it.
pub const EDGE: f32 = 12.0;
/// The side of nearly everything that can be pressed.
pub const CELL: f32 = 48.0;
/// The least it can be.
pub const LEAST: f32 = 45.0;
pub const GAP: f32 = 6.0;
pub const CARD_GAP: f32 = 8.0;
const PAD: f32 = 12.0;
/// The parts with their names, and only with their drawings.
const RAIL: f32 = 156.0;
/// Under this width there is no room for the names.
pub const WIDE: f32 = 820.0;
/// Under this one, one list of pieces goes under the other.
const PAIR: f32 = 560.0;
/// The name of what is chosen when it is beside its answers, and over them.
const BESIDE: (f32, f32) = (104.0, 190.0);
/// What a letter of a name takes, a little more than it does.
const LETTER: f32 = 7.8;
const OVER: f32 = 30.0;
/// The name of an answer, over its drawing.
pub const NAME: f32 = 26.0;
/// A row of the small terminals, and the air around them.
pub const ROW: f32 = 20.5;
pub const FRAME: f32 = 5.0;
pub const AIR: f32 = 8.0;

pub const SIZE: (f32, f32) = (1120.0, 820.0);
pub const LEAST_SIZE: (f32, f32) = (480.0, 560.0);

/// Something that can be pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Id {
    Undo,
    Reset,
    Close,
    Part(Part),
    /// Of what there is to choose, which one, and which of its answers.
    Choice(usize, usize),
    /// The number of one of them, down and up.
    Less(usize),
    Bigger(usize),
    /// What is written in one of them.
    Field(usize),
    /// The detail of the part.
    More,
    /// A piece in its list: it opens what it has to choose, and can be taken
    /// to another place.
    Piece(Piece),
    Out(Piece),
    Search,
    Group(usize),
    /// A piece that is out.
    Add(Piece),
    /// Out of what a piece has to choose.
    Back,
    Raise(Piece),
    Lower(Piece),
    /// The side of the piece that is open.
    Side(usize),
}

impl Id {
    /// The keyboard stops here. A piece goes out with the key that deletes.
    pub fn stops(self) -> bool {
        !matches!(self, Self::Out(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub id: Id,
    pub rect: Rect,
    /// Tab goes from one group to the next; inside of one, the arrows.
    pub group: usize,
}

/// A name, with its middle at the left of the text.
#[derive(Debug, Clone, PartialEq)]
pub struct Name {
    pub text: &'static str,
    pub x: f32,
    pub y: f32,
}

/// Something to choose, as far as it takes room.
#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    /// `None` when it is the name of the part itself.
    pub title: Option<&'static str>,
    pub shown: Shown,
    pub takes: Takes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Takes {
    /// So many answers, and the rows of terminal the tallest one has.
    Answers(usize, usize),
    Number,
    Text,
}

/// What is under the terminal.
#[derive(Debug, Clone)]
pub enum Sheet {
    Asks {
        asks: Vec<Card>,
        /// There is a detail, and it is open or not.
        more: Option<bool>,
        /// How many of them are not of the detail.
        first: usize,
    },
    Pieces {
        sides: Vec<Vec<Piece>>,
        titles: Vec<&'static str>,
        groups: usize,
        spare: Vec<Piece>,
    },
    Piece {
        piece: Piece,
        sides: usize,
        title: &'static str,
        asks: Vec<Card>,
    },
}

/// What decides where things go.
#[derive(Debug, Clone)]
pub struct Facts {
    pub size: (f32, f32),
    pub parts: Vec<Part>,
    pub sheet: Sheet,
    pub scroll: f32,
}

#[derive(Debug, Clone, Default)]
pub struct Layout {
    /// The parts have their names.
    pub wide: bool,
    /// The bar with the title: the window is moved from here.
    pub header: Rect,
    pub terminal: Rect,
    /// Where the cards are seen. They move inside it.
    pub viewport: Rect,
    /// How far they can go.
    pub reach: f32,
    pub scroll: f32,
    pub cards: Vec<Rect>,
    pub names: Vec<Name>,
    /// The list of each side, whole, to let go of a piece in it.
    pub lists: Vec<Rect>,
    /// Always in their place.
    pub fixed: Vec<Target>,
    /// They move with the cards.
    pub moving: Vec<Target>,
}

/// `count` cells of the same width in a row.
fn row(x: f32, y: f32, width: f32, height: f32, count: usize) -> impl Iterator<Item = Rect> {
    let each = (width - GAP * (count as f32 - 1.0)) / count as f32;
    (0..count).map(move |n| Rect::new(x + n as f32 * (each + GAP), y, each, height))
}

pub fn layout(facts: &Facts) -> Layout {
    let (width, height) = facts.size;
    let wide = width >= WIDE;
    let inside = width - 2.0 * EDGE;
    let mut out = Layout {
        wide,
        header: Rect::new(EDGE, EDGE, inside, CELL),
        ..Layout::default()
    };
    let right = EDGE + inside;
    for (n, id) in [Id::Undo, Id::Reset, Id::Close].into_iter().enumerate() {
        let x = right - CELL - (2 - n) as f32 * (CELL + GAP);
        out.fixed.push(Target {
            id,
            rect: Rect::new(x, EDGE, CELL, CELL),
            group: n,
        });
    }
    let top = EDGE + CELL + CARD_GAP;
    let rail = if wide { RAIL } else { CELL };
    for (n, part) in facts.parts.iter().enumerate() {
        let y = top + n as f32 * (CELL + GAP);
        out.fixed.push(Target {
            id: Id::Part(*part),
            rect: Rect::new(EDGE, y, rail, CELL),
            group: 3,
        });
    }

    let x = EDGE + rail + CARD_GAP;
    let content = right - x;
    let tall = (height * 0.302).clamp(150.0, 380.0);
    out.terminal = Rect::new(x, top, content, tall);
    let y = top + tall + CARD_GAP;
    // Down to the border of the window: what moves goes under it.
    out.viewport = Rect::new(x, y, content, (height - y).max(0.0));

    let mut page = Column {
        x,
        y,
        width: content,
        group: 4,
        beside: BESIDE.0,
        out: &mut out,
    };
    if let Sheet::Asks { asks, .. } | Sheet::Piece { asks, .. } = &facts.sheet {
        // The same for all of them, so that the answers are in a column.
        let names = asks.iter().filter(|a| is_small(a)).filter_map(|a| a.title);
        let long = names.map(|n| n.chars().count()).max().unwrap_or(0);
        page.beside = (long as f32 * LETTER + 14.0).clamp(BESIDE.0, BESIDE.1);
    }
    match &facts.sheet {
        Sheet::Asks { asks, more, first } => page.asks(asks, *more, *first),
        Sheet::Pieces {
            sides,
            titles,
            groups,
            spare,
        } => page.pieces(sides, titles, *groups, spare),
        Sheet::Piece {
            piece,
            sides,
            title,
            asks,
        } => page.piece(*piece, *sides, title, asks),
    }
    let end = page.y - CARD_GAP + EDGE;
    out.reach = (end - height).max(0.0);
    out.scroll = facts.scroll.clamp(0.0, out.reach);
    let up = -out.scroll;
    for card in out.cards.iter_mut().chain(&mut out.lists) {
        *card = card.moved(0.0, up);
    }
    for name in &mut out.names {
        name.y += up;
    }
    for target in &mut out.moving {
        target.rect = target.rect.moved(0.0, up);
    }
    out
}

/// The least width an answer needs to be told from the others.
fn least(shown: Shown) -> f32 {
    match shown {
        Shown::Tool => 400.0,
        Shown::Look | Shown::Prompt | Shown::Font | Shown::Line => 286.0,
        Shown::Sign | Shown::Past | Shown::Swatch => 200.0,
        Shown::Piece => 140.0,
        Shown::Name => 116.0,
        Shown::Hue(_) => CELL,
    }
}

/// How many go in a row, without leaving one alone in the last.
fn per_row(shown: Shown, count: usize, width: f32) -> usize {
    let most = ((width + GAP) / (least(shown) + GAP)).floor().max(1.0) as usize;
    if count <= most {
        return count.max(1);
    }
    if most > 2 && count % most == 1 && !matches!(shown, Shown::Hue(_)) {
        return most - 1;
    }
    most
}

struct Column<'a> {
    x: f32,
    y: f32,
    width: f32,
    group: usize,
    /// The width of the names beside their answers.
    beside: f32,
    out: &'a mut Layout,
}

/// Its name goes beside its answers, if there is room.
fn is_small(ask: &Card) -> bool {
    matches!(ask.shown, Shown::Hue(_) | Shown::Name | Shown::Piece)
        || !matches!(ask.takes, Takes::Answers(..))
}

impl Column<'_> {
    fn add(&mut self, id: Id, rect: Rect) {
        let group = self.group;
        self.out.moving.push(Target { id, rect, group });
    }

    /// A card down from here, and the air after it.
    fn card(&mut self, height: f32) {
        self.out
            .cards
            .push(Rect::new(self.x, self.y, self.width, height));
        self.y += height + CARD_GAP;
        self.group += 1;
    }

    fn name(&mut self, text: &'static str, x: f32, y: f32) {
        self.out.names.push(Name { text, x, y });
    }

    fn asks(&mut self, asks: &[Card], more: Option<bool>, first: usize) {
        for (n, ask) in asks.iter().enumerate().take(first) {
            self.ask(n, ask);
        }
        let Some(open) = more else { return };
        let rect = Rect::new(self.x, self.y, self.width, CELL);
        self.add(Id::More, rect);
        self.group += 1;
        self.y += CELL + CARD_GAP;
        if open {
            for (n, ask) in asks.iter().enumerate().skip(first) {
                self.ask(n, ask);
            }
        }
    }

    /// The card of something to choose, with its answers.
    fn ask(&mut self, n: usize, ask: &Card) {
        // A name beside its answers, or over them when they need all the room.
        let beside = is_small(ask) && self.width >= PAIR - 100.0;
        let (mut x, mut y) = (self.x + PAD, self.y + PAD);
        let mut width = self.width - 2.0 * PAD;
        match ask.title {
            Some(title) if beside => {
                // Under it, the name of the color that is chosen.
                let up = if matches!(ask.shown, Shown::Hue(_)) {
                    9.0
                } else {
                    0.0
                };
                self.name(title, x + 4.0, y + CELL / 2.0 - up);
                x += self.beside;
                width -= self.beside;
            }
            Some(title) => {
                self.name(title, x + 4.0, y + OVER / 2.0 - 3.0);
                y += OVER;
            }
            None => {}
        }
        let (count, rows) = match ask.takes {
            Takes::Answers(count, rows) => (count, rows),
            Takes::Number => {
                self.add(Id::Less(n), Rect::new(x, y, CELL, CELL));
                let up = Rect::new(x + 2.0 * CELL + 2.0 * GAP, y, CELL, CELL);
                self.add(Id::Bigger(n), up);
                self.card(y + CELL + PAD - self.y);
                return;
            }
            Takes::Text => {
                self.add(Id::Field(n), Rect::new(x, y, width.min(420.0), CELL));
                self.card(y + CELL + PAD - self.y);
                return;
            }
        };
        let height = match ask.shown {
            Shown::Hue(_) | Shown::Name => CELL,
            Shown::Swatch => NAME + 40.0 + FRAME,
            _ => NAME + rows.max(1) as f32 * ROW + 2.0 * AIR + FRAME,
        };
        let each = per_row(ask.shown, count, width);
        // A few short words do not need the whole width.
        let wide = match ask.shown {
            Shown::Name => width.min(each as f32 * (168.0 + GAP) - GAP),
            Shown::Piece => width.min(each as f32 * (200.0 + GAP) - GAP),
            Shown::Hue(_) => each as f32 * (CELL + GAP) - GAP,
            _ => width,
        };
        for at in 0..count {
            let y = y + (at / each) as f32 * (height + GAP);
            if let Some(rect) = row(x, y, wide, height, each).nth(at % each) {
                self.add(Id::Choice(n, at), rect);
            }
        }
        let lines = count.div_ceil(each) as f32;
        self.card(y + lines * (height + GAP) - GAP + PAD - self.y);
    }

    fn pieces(
        &mut self,
        sides: &[Vec<Piece>],
        titles: &[&'static str],
        groups: usize,
        spare: &[Piece],
    ) {
        let across = if self.width >= PAIR { 2 } else { 1 };
        let width = (self.width - CARD_GAP * (across as f32 - 1.0)) / across as f32;
        for (at, pair) in sides.chunks(across).enumerate() {
            // Room for one more than there are, to let go of it there.
            let most = pair.iter().map(Vec::len).max().unwrap_or(0).max(1) as f32;
            let tall = OVER + most * (CELL + GAP) - GAP + 2.0 * PAD - 4.0;
            for (n, pieces) in pair.iter().enumerate() {
                let x = self.x + n as f32 * (width + CARD_GAP);
                let card = Rect::new(x, self.y, width, tall);
                self.out.cards.push(card);
                self.out.lists.push(card);
                let title = titles.get(at * across + n).copied().unwrap_or_default();
                self.name(title, x + PAD + 4.0, self.y + PAD - 2.0 + OVER / 2.0 - 3.0);
                for (down, piece) in pieces.iter().enumerate() {
                    let y = self.y + PAD - 4.0 + OVER + down as f32 * (CELL + GAP);
                    let whole = width - 2.0 * PAD;
                    let body = Rect::new(x + PAD, y, whole - CELL, CELL);
                    self.add(Id::Piece(*piece), body);
                    let out = Rect::new(body.right(), y, CELL, CELL);
                    self.add(Id::Out(*piece), out);
                }
                self.group += 1;
            }
            self.y += tall + CARD_GAP;
        }

        let top = self.y;
        let (x, inner) = (self.x + PAD, self.width - 2.0 * PAD);
        let mut y = top + PAD;
        // The search, and the groups beside it if they fit.
        let beside = inner - 208.0 >= groups as f32 * 92.0;
        let search = if beside { 202.0 } else { inner };
        self.add(Id::Search, Rect::new(x, y, search, CELL));
        self.group += 1;
        let (from, wide, each) = if beside {
            (x + 208.0, inner - 208.0, groups.max(1))
        } else {
            y += CELL + GAP;
            (x, inner, ((inner + GAP) / (92.0 + GAP)).max(1.0) as usize)
        };
        for n in 0..groups {
            let y = y + (n / each) as f32 * (CELL + GAP);
            if let Some(rect) = row(from, y, wide, CELL, each).nth(n % each) {
                self.add(Id::Group(n), rect);
            }
        }
        self.group += 1;
        y += groups.div_ceil(each) as f32 * (CELL + GAP);
        let each = (((inner + GAP) / (260.0 + GAP)) as usize).max(1);
        for (n, piece) in spare.iter().enumerate() {
            let y = y + (n / each) as f32 * (CELL + GAP);
            if let Some(rect) = row(x, y, inner, CELL, each).nth(n % each) {
                self.add(Id::Add(*piece), rect);
            }
        }
        // Never so short that it jumps when nothing is found.
        let lines = spare.len().div_ceil(each).max(1) as f32;
        y += lines * (CELL + GAP) - GAP;
        self.card(y + PAD - top);
    }

    fn piece(&mut self, piece: Piece, sides: usize, title: &'static str, asks: &[Card]) {
        let (x, y) = (self.x + PAD, self.y + PAD);
        let right = self.x + self.width - PAD;
        self.add(Id::Back, Rect::new(x, y, CELL, CELL));
        self.group += 1;
        for (n, id) in [Id::Raise(piece), Id::Lower(piece), Id::Out(piece)]
            .into_iter()
            .enumerate()
        {
            let x = right - CELL - (2 - n) as f32 * (CELL + GAP);
            self.add(id, Rect::new(x, y, CELL, CELL));
        }
        self.card(CELL + 2.0 * PAD);
        let y = self.y + PAD;
        let beside = self.width >= PAIR - 100.0;
        let from = if beside { x + self.beside } else { x };
        self.name(title, x + 4.0, y + if beside { CELL } else { OVER } / 2.0);
        let y = if beside { y } else { y + OVER };
        let each = if right - from >= 640.0 { sides } else { 2 };
        let wide = (right - from).min(each as f32 * 174.0);
        for n in 0..sides {
            let y = y + (n / each) as f32 * (CELL + GAP);
            if let Some(rect) = row(from, y, wide, CELL, each).nth(n % each) {
                self.add(Id::Side(n), rect);
            }
        }
        let lines = sides.div_ceil(each) as f32;
        self.card(y - self.y + lines * (CELL + GAP) - GAP + PAD);
        for (n, ask) in asks.iter().enumerate() {
            self.ask(n, ask);
        }
    }
}

impl Layout {
    pub fn targets(&self) -> impl Iterator<Item = &Target> {
        self.fixed.iter().chain(&self.moving)
    }

    pub fn target(&self, id: Id) -> Option<&Target> {
        self.targets().find(|t| t.id == id)
    }

    pub fn rect(&self, id: Id) -> Option<Rect> {
        self.target(id).map(|t| t.rect)
    }

    /// What is at a point.
    pub fn at(&self, x: f32, y: f32) -> Option<Id> {
        let hit = |targets: &[Target]| {
            let found = targets.iter().find(|t| t.rect.holds(x, y));
            found.map(|t| t.id)
        };
        hit(&self.fixed).or_else(|| {
            self.viewport
                .holds(x, y)
                .then(|| hit(&self.moving))
                .flatten()
        })
    }

    /// The row of a piece in its list, with the button that takes it out.
    pub fn piece(&self, piece: Piece) -> Option<Rect> {
        let body = self.rect(Id::Piece(piece))?;
        let out = self.rect(Id::Out(piece))?;
        Some(Rect {
            w: out.right() - body.x,
            ..body
        })
    }

    /// Where a piece would go if it was let go at a point: the side, and how
    /// many are before it without counting itself.
    pub fn slot(&self, piece: Piece, x: f32, y: f32) -> Option<(usize, usize)> {
        if !self.viewport.holds(x, y) {
            return None;
        }
        let side = self.lists.iter().position(|l| l.inset(-3.0).holds(x, y))?;
        Some((side, self.above(piece, side, y)))
    }

    fn above(&self, piece: Piece, side: usize, y: f32) -> usize {
        self.in_list(side)
            .filter(|(p, r)| *p != piece && r.center().1 < y)
            .count()
    }

    /// The rows of a list.
    pub fn in_list(&self, side: usize) -> impl Iterator<Item = (Piece, Rect)> + '_ {
        let list = self.lists.get(side).copied().unwrap_or_default();
        self.moving.iter().filter_map(move |t| match t.id {
            Id::Piece(piece) if list.holds(t.rect.x, t.rect.y) => Some((piece, t.rect)),
            _ => None,
        })
    }

    /// How far the cards have to be for a target to be seen whole.
    pub fn scroll_to(&self, id: Id) -> f32 {
        let Some(target) = self.moving.iter().find(|t| t.id == id) else {
            return self.scroll;
        };
        let (top, bottom) = (self.viewport.y, self.viewport.bottom() - EDGE);
        let rect = target.rect;
        let to = if rect.y < top {
            self.scroll - (top - rect.y) - GAP
        } else if rect.bottom() > bottom {
            self.scroll + (rect.bottom() - bottom)
        } else {
            self.scroll
        };
        to.clamp(0.0, self.reach)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nosh_config::section::piece::PIECES;

    const SIZES: &[(f32, f32)] = &[
        SIZE,
        LEAST_SIZE,
        (560.0, 720.0),
        (819.0, 700.0),
        (820.0, 600.0),
        (1280.0, 500.0),
        (2560.0, 1440.0),
    ];

    fn card(shown: Shown, count: usize, rows: usize) -> Card {
        Card {
            title: Some("Algo"),
            shown,
            takes: Takes::Answers(count, rows),
        }
    }

    /// Dozens of pieces and a dozen looks: more than there are today.
    fn sheets() -> Vec<Sheet> {
        let all: Vec<Piece> = PIECES.iter().map(|p| p.1).collect();
        let (some, rest) = all.split_at(4);
        let asks = vec![
            card(Shown::Look, 12, 3),
            card(Shown::Sign, 3, 1),
            card(Shown::Past, 4, 6),
            card(Shown::Swatch, 9, 0),
            card(Shown::Hue(nosh_config::Token::Accent), 12, 0),
            card(Shown::Name, 11, 0),
            card(Shown::Piece, 11, 1),
            Card {
                takes: Takes::Number,
                ..card(Shown::Name, 0, 0)
            },
            Card {
                takes: Takes::Text,
                ..card(Shown::Name, 0, 0)
            },
        ];
        let pieces = |sides: Vec<Vec<Piece>>| Sheet::Pieces {
            titles: vec!["Lado"; sides.len()],
            sides,
            groups: 7,
            spare: rest.to_vec(),
        };
        vec![
            Sheet::Asks {
                asks: asks.clone(),
                more: Some(true),
                first: 4,
            },
            pieces(vec![some.to_vec(), Vec::new()]),
            pieces(vec![some[..1].to_vec(), some[1..].to_vec(), vec![], vec![]]),
            Sheet::Piece {
                piece: Piece::Vpn,
                sides: 4,
                title: "Lado",
                asks,
            },
        ]
    }

    fn all() -> impl Iterator<Item = ((f32, f32), Layout)> {
        SIZES.iter().flat_map(|size| {
            sheets().into_iter().map(|sheet| {
                let facts = Facts {
                    size: *size,
                    parts: nosh_config::describe::PARTS.iter().map(|p| p.0).collect(),
                    sheet,
                    scroll: 0.0,
                };
                (*size, layout(&facts))
            })
        })
    }

    #[test]
    fn everything_that_is_pressed_is_big_enough() {
        for ((width, height), layout) in all() {
            for scale in [1.0f32, 1.25, 1.333_333, 1.5, 1.6, 1.75, 2.0] {
                for target in layout.targets() {
                    let r = target.rect;
                    // In real pixels, where each edge lands.
                    let side = |a: f32, b: f32| ((b * scale).round() - (a * scale).round()) / scale;
                    let (w, h) = (side(r.x, r.right()), side(r.y, r.bottom()));
                    assert!(
                        r.w >= LEAST && r.h >= LEAST && w > LEAST - 1.0 && h > LEAST - 1.0,
                        "{:?} is {}x{} at {width}x{height}",
                        target.id,
                        r.w,
                        r.h
                    );
                }
            }
        }
    }

    #[test]
    fn nothing_is_over_something_else_or_out_of_its_card() {
        for ((width, height), layout) in all() {
            let targets: Vec<&Target> = layout.moving.iter().collect();
            for (n, a) in targets.iter().enumerate() {
                for b in &targets[n + 1..] {
                    let (a, b, at) = (a.rect, b.rect, (a.id, b.id));
                    let apart = a.right() <= b.x + 0.01
                        || b.right() <= a.x + 0.01
                        || a.bottom() <= b.y + 0.01
                        || b.bottom() <= a.y + 0.01;
                    assert!(apart, "{at:?} at {width}x{height}");
                }
            }
            for target in &layout.moving {
                let r = target.rect;
                let home = target.id == Id::More
                    || layout.cards.iter().any(|c| {
                        r.x >= c.x - 0.01
                            && r.y >= c.y - 0.01
                            && r.right() <= c.right() + 0.01
                            && r.bottom() <= c.bottom() + 0.01
                    });
                assert!(home, "{:?} at {width}x{height}", target.id);
            }
            for card in &layout.cards {
                assert!(card.right() <= width - EDGE + 0.01);
            }
            assert!(layout.terminal.h >= 150.0);
        }
    }

    #[test]
    fn what_is_let_go_goes_where_it_is_seen() {
        let sheet = Sheet::Pieces {
            sides: vec![vec![Piece::Dir, Piece::Git], vec![Piece::Target]],
            titles: vec!["Izquierda", "Derecha"],
            groups: 3,
            spare: vec![Piece::Vpn],
        };
        let facts = Facts {
            size: SIZE,
            parts: vec![Part::Pieces],
            sheet,
            scroll: 0.0,
        };
        let layout = layout(&facts);
        let of = |id| layout.rect(id).unwrap();
        let (x, y) = of(Id::Piece(Piece::Git)).center();
        assert_eq!(layout.slot(Piece::Vpn, x, y - 4.0), Some((0, 1)));
        assert_eq!(layout.slot(Piece::Vpn, x, y + 4.0), Some((0, 2)));
        assert_eq!(layout.slot(Piece::Git, x, y + 4.0), Some((0, 1)), "itself");
        let (x, y) = of(Id::Piece(Piece::Target)).center();
        assert_eq!(layout.slot(Piece::Git, x, y - 4.0), Some((1, 0)));
        let (x, y) = of(Id::Search).center();
        assert_eq!(layout.slot(Piece::Git, x, y), None);
    }

    #[test]
    fn what_does_not_fit_moves() {
        for ((_, height), first) in all() {
            if first.reach == 0.0 {
                continue;
            }
            let last = first.moving.last().unwrap().id;
            let to = first.scroll_to(last);
            assert!(to > 0.0 && to <= first.reach, "{last:?} {to}");
            // What is under the terminal does not answer.
            let (x, y) = first.terminal.center();
            assert_eq!(first.at(x, y), None);
            assert!(first.viewport.bottom() <= height + 0.01);
        }
    }
}
