//! Where everything goes, in logical pixels, from the design (its sizes are
//! the numbers here). Nothing is drawn in this file, so that a test can
//! measure it.

use crate::canvas::Rect;
use nosh_config::section::Piece;
use nosh_preview::Page;

/// The border of the window and the air inside it.
pub const EDGE: f32 = 12.0;
/// The side of nearly everything that can be pressed.
pub const CELL: f32 = 48.0;
/// The least it can be.
pub const LEAST: f32 = 45.0;
const GAP: f32 = 6.0;
pub const CARD_GAP: f32 = 8.0;
const CARD_PAD: f32 = 12.0;
/// The controls beside the terminal.
const CONTROLS: f32 = 425.0;
/// A row with a name: its card, and where what can be pressed starts.
const ROW: f32 = 60.0;
const NAME: f32 = 84.0;
const SPACING: f32 = 160.0;
/// Under this width the terminal goes on top.
pub const WIDE: f32 = 900.0;
const SMALL_TERMINAL: f32 = 172.0;
/// The cards of the first page, which are the most: with room to spare the
/// terminal on top takes it, and nothing moves from one page to the other.
const CARDS: f32 = 638.0;

pub const SIZE: (f32, f32) = (1100.0, 774.0);
pub const LEAST_SIZE: (f32, f32) = (480.0, 560.0);

/// Something that can be pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Id {
    Reset,
    Close,
    Tab(Page),
    /// By its place in the list of its key, as the rest that have a number.
    Layout(usize),
    PieceBack(Piece),
    Piece(Piece),
    PieceForward(Piece),
    Past(usize),
    Mark(usize),
    Spacing,
    Theme(usize),
    Accent(usize),
    Mine(usize),
    Error(usize),
    Commands(usize),
}

/// What Tab goes through; inside each one, the arrows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Tabs,
    Layout,
    Pieces,
    Past,
    Mark,
    Spacing,
    Theme,
    Accent,
    Mine,
    Error,
    Commands,
    Reset,
    Close,
}

impl Id {
    pub fn group(self) -> Group {
        match self {
            Self::Reset => Group::Reset,
            Self::Close => Group::Close,
            Self::Tab(_) => Group::Tabs,
            Self::Layout(_) => Group::Layout,
            Self::PieceBack(_) | Self::Piece(_) | Self::PieceForward(_) => Group::Pieces,
            Self::Past(_) => Group::Past,
            Self::Mark(_) => Group::Mark,
            Self::Spacing => Group::Spacing,
            Self::Theme(_) => Group::Theme,
            Self::Accent(_) => Group::Accent,
            Self::Mine(_) => Group::Mine,
            Self::Error(_) => Group::Error,
            Self::Commands(_) => Group::Commands,
        }
    }

    /// The keyboard stops here. The arrows of a piece are Alt and an arrow.
    pub fn stops(self) -> bool {
        !matches!(self, Self::PieceBack(_) | Self::PieceForward(_))
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub id: Id,
    pub rect: Rect,
}

/// The name of a row, with its middle at the left of the text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Name {
    pub text: &'static str,
    pub x: f32,
    pub y: f32,
}

/// What decides where things go.
#[derive(Debug, Clone)]
pub struct Facts {
    pub size: (f32, f32),
    pub page: Page,
    /// The six pieces in their order.
    pub order: Vec<Piece>,
    pub scroll: f32,
}

#[derive(Debug, Clone, Default)]
pub struct Layout {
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
    let button = |n: f32| Rect::new(right - CELL - n * (CELL + GAP), EDGE, CELL, CELL);
    out.fixed.push(Target {
        id: Id::Reset,
        rect: button(1.0),
    });
    out.fixed.push(Target {
        id: Id::Close,
        rect: button(0.0),
    });

    let mut y = EDGE + CELL + CARD_GAP;
    let column = if wide {
        let x = EDGE + CONTROLS + CARD_GAP;
        out.terminal = Rect::new(x, y, right - x, height - EDGE - y);
        CONTROLS
    } else {
        let rest = 2.0 * CARD_GAP + CELL + CARDS + EDGE;
        let tall = SMALL_TERMINAL.max(height - y - rest);
        out.terminal = Rect::new(EDGE, y, inside, tall);
        y += tall + CARD_GAP;
        inside
    };
    for (rect, page) in row(EDGE, y, column, CELL, 2).zip([Page::Shape, Page::Color]) {
        out.fixed.push(Target {
            id: Id::Tab(page),
            rect,
        });
    }
    y += CELL + CARD_GAP;
    // Down to the border of the window: what moves goes under it.
    out.viewport = Rect::new(EDGE, y, column, (height - y).max(0.0));

    let mut page = Column {
        x: EDGE,
        y,
        width: column,
        out: &mut out,
    };
    match facts.page {
        Page::Shape => page.shape(&facts.order),
        Page::Color => page.color(),
    }
    let end = page.y - CARD_GAP + EDGE;
    out.reach = (end - height).max(0.0);
    out.scroll = facts.scroll.clamp(0.0, out.reach);
    let up = -out.scroll;
    for card in &mut out.cards {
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

/// The target of a cell, by its number.
type Which = fn(usize) -> Id;

struct Column<'a> {
    x: f32,
    y: f32,
    width: f32,
    out: &'a mut Layout,
}

/// The boxes of the four layouts: two of them take two rows of terminal.
const LAYOUTS: [f32; 4] = [56.0, 56.0, 80.0, 80.0];
const LINE_BOX: f32 = 56.0;
const PER_ROW: usize = 6;

impl Column<'_> {
    fn add(&mut self, id: Id, rect: Rect) {
        self.out.moving.push(Target { id, rect });
    }

    fn card(&mut self, x: f32, width: f32, height: f32) {
        self.out.cards.push(Rect::new(x, self.y, width, height));
    }

    fn name(&mut self, text: &'static str, x: f32, y: f32) {
        self.out.names.push(Name { text, x, y });
    }

    /// A card with a name and some cells.
    fn cells(&mut self, text: &'static str, width: f32, id: impl Fn(usize) -> Id, count: usize) {
        self.card(self.x, width, ROW);
        self.name(text, self.x + 14.0, self.y + ROW / 2.0);
        let y = self.y + GAP;
        for (n, rect) in row(self.x + NAME, y, width - NAME - GAP, CELL, count).enumerate() {
            self.add(id(n), rect);
        }
    }

    fn shape(&mut self, order: &[Piece]) {
        let (x, inner) = (self.x + CARD_PAD, self.width - 2.0 * CARD_PAD);
        let tall = LAYOUTS.iter().sum::<f32>() + GAP * 3.0 + 2.0 * CARD_PAD;
        self.card(self.x, self.width, tall);
        let mut y = self.y + CARD_PAD;
        for (n, height) in LAYOUTS.iter().enumerate() {
            self.add(Id::Layout(n), Rect::new(x, y, inner, *height));
            y += height + GAP;
        }
        self.y += tall + CARD_GAP;

        let rows = order.len().div_ceil(2) as f32;
        let tall = rows * (CELL + GAP) - GAP + 2.0 * CARD_PAD;
        self.card(self.x, self.width, tall);
        for (n, piece) in order.iter().enumerate() {
            let y = self.y + CARD_PAD + (n / 2) as f32 * (CELL + GAP);
            let Some(cell) = row(x, y, inner, CELL, 2).nth(n % 2) else {
                continue;
            };
            let back = Rect { w: LEAST, ..cell };
            self.add(Id::PieceBack(*piece), back);
            let middle = Rect::new(cell.x + LEAST, y, cell.w - 2.0 * LEAST, CELL);
            self.add(Id::Piece(*piece), middle);
            self.add(Id::PieceForward(*piece), back.moved(cell.w - LEAST, 0.0));
        }
        self.y += tall + CARD_GAP;

        self.cells("Pasado", self.width, Id::Past, 4);
        self.y += ROW + CARD_GAP;
        let marks = self.width - SPACING - GAP;
        self.cells("Marca", marks, Id::Mark, 3);
        let x = self.x + self.width - SPACING;
        self.card(x, SPACING, ROW);
        self.name("Aire", x + 14.0, self.y + ROW / 2.0);
        self.add(Id::Spacing, Rect::new(x, self.y, SPACING, ROW));
        self.y += ROW + CARD_GAP;
    }

    fn color(&mut self) {
        self.cells("Tema", self.width, Id::Theme, 3);
        self.y += ROW + CARD_GAP;

        let groups: [(&'static str, Which, usize); 3] = [
            ("Acento", Id::Accent, nosh_preview::ACCENTS.len()),
            ("Mío", Id::Mine, 5),
            ("Error", Id::Error, 4),
        ];
        let tall = |count: usize| count.div_ceil(PER_ROW) as f32 * CELL + GAP;
        let all = groups.iter().map(|g| tall(g.2)).sum::<f32>() + GAP;
        self.card(self.x, self.width, all);
        let step = (self.width - NAME - GAP - CELL) / (PER_ROW as f32 - 1.0);
        let mut y = self.y + GAP;
        for (text, id, count) in groups {
            self.name(text, self.x + 14.0, y + CELL / 2.0);
            for n in 0..count {
                let x = self.x + NAME + (n % PER_ROW) as f32 * step;
                let down = (n / PER_ROW) as f32 * CELL;
                self.add(id(n), Rect::new(x, y + down, CELL, CELL));
            }
            y += tall(count);
        }
        self.y += all + CARD_GAP;

        let commands = nosh_config::section::line::COMMANDS.len();
        let tall = commands as f32 * (LINE_BOX + GAP) - GAP + 2.0 * CARD_PAD;
        self.card(self.x, self.width, tall);
        let (x, inner) = (self.x + CARD_PAD, self.width - 2.0 * CARD_PAD);
        for n in 0..commands {
            let y = self.y + CARD_PAD + n as f32 * (LINE_BOX + GAP);
            self.add(Id::Commands(n), Rect::new(x, y, inner, LINE_BOX));
        }
        self.y += tall + CARD_GAP;
    }
}

impl Layout {
    pub fn targets(&self) -> impl Iterator<Item = &Target> {
        self.fixed.iter().chain(&self.moving)
    }

    pub fn rect(&self, id: Id) -> Option<Rect> {
        self.targets().find(|t| t.id == id).map(|t| t.rect)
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

    /// How far the cards have to be for a target to be seen whole.
    pub fn scroll_to(&self, id: Id) -> f32 {
        let Some(target) = self.moving.iter().find(|t| t.id == id) else {
            return self.scroll;
        };
        let (top, bottom) = (self.viewport.y, self.viewport.bottom() - EDGE);
        let rect = target.rect;
        let to = if rect.y < top {
            self.scroll - (top - rect.y)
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

    fn facts(width: f32, height: f32, page: Page) -> Facts {
        Facts {
            size: (width, height),
            page,
            order: nosh_preview::arrange(&[]),
            scroll: 0.0,
        }
    }

    const SIZES: &[(f32, f32)] = &[
        SIZE,
        LEAST_SIZE,
        (560.0, 720.0),
        (899.0, 700.0),
        (900.0, 600.0),
        (1280.0, 500.0),
        (2560.0, 1440.0),
    ];

    #[test]
    fn everything_that_is_pressed_is_big_enough() {
        for (width, height) in SIZES {
            for page in [Page::Shape, Page::Color] {
                let layout = layout(&facts(*width, *height, page));
                for scale in [1.0f32, 1.25, 1.333_333, 1.5, 1.6, 1.75, 2.0] {
                    for target in layout.targets() {
                        let r = target.rect;
                        // In real pixels, where each edge lands.
                        let side =
                            |a: f32, b: f32| ((b * scale).round() - (a * scale).round()) / scale;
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
    }

    #[test]
    fn nothing_is_over_something_else_or_out_of_its_card() {
        for (width, height) in SIZES {
            for page in [Page::Shape, Page::Color] {
                let layout = layout(&facts(*width, *height, page));
                let all: Vec<&Target> = layout.targets().collect();
                for (n, a) in all.iter().enumerate() {
                    for b in &all[n + 1..] {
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
                    let home = layout.cards.iter().any(|c| {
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
            }
        }
    }

    /// Measured in the pictures of the design, at 1.25, a pixel up or down.
    /// The lines are one more than in those pictures: the look with a hue per
    /// role came later.
    #[test]
    fn the_places_are_those_of_the_design() {
        let shape = layout(&facts(SIZE.0, SIZE.1, Page::Shape));
        let color = layout(&facts(SIZE.0, SIZE.1, Page::Color));
        let order = nosh_preview::arrange(&[]);
        let of = |layout: &Layout, id| layout.rect(id).unwrap();
        for (what, rect, want) in [
            ("reset", of(&shape, Id::Reset), [1232, 15, 1292, 75]),
            ("close", of(&shape, Id::Close), [1300, 15, 1360, 75]),
            (
                "shape",
                of(&shape, Id::Tab(Page::Shape)),
                [15, 85, 277, 145],
            ),
            (
                "color",
                of(&shape, Id::Tab(Page::Color)),
                [284, 85, 546, 145],
            ),
            ("terminal", shape.terminal, [556, 85, 1360, 952]),
            ("layouts", shape.cards[0], [15, 155, 546, 548]),
            ("classic", of(&shape, Id::Layout(0)), [30, 170, 531, 240]),
            ("above", of(&shape, Id::Layout(2)), [30, 325, 531, 425]),
            ("below", of(&shape, Id::Layout(3)), [30, 432, 531, 532]),
            ("pieces", shape.cards[1], [15, 558, 546, 782]),
            ("past", of(&shape, Id::Past(0)), [120, 800, 219, 860]),
            ("nothing", of(&shape, Id::Past(3)), [440, 800, 539, 860]),
            ("ghost", of(&shape, Id::Mark(0)), [120, 885, 185, 945]),
            ("spacing", of(&shape, Id::Spacing), [346, 878, 546, 952]),
            ("system", of(&color, Id::Theme(0)), [120, 162, 255, 222]),
            ("light", of(&color, Id::Theme(2)), [404, 162, 539, 222]),
            ("colors", color.cards[1], [15, 240, 546, 510]),
            ("lines", color.cards[2], [15, 520, 546, 853]),
            ("vivid", of(&color, Id::Commands(0)), [30, 535, 531, 605]),
            ("off", of(&color, Id::Commands(3)), [30, 768, 531, 838]),
        ] {
            let got =
                [rect.x, rect.y, rect.right(), rect.bottom()].map(|v| (v * 1.25).round() as i32);
            let near = got.iter().zip(&want).all(|(a, b)| (a - b).abs() <= 1);
            assert!(near, "{what}: {got:?} and not {want:?}");
        }
        // The middle of the circles.
        for (id, want) in [
            (Id::Accent(0), (150, 277)),
            (Id::Accent(5), (509, 277)),
            (Id::Accent(11), (509, 337)),
            (Id::Mine(4), (437, 405)),
            (Id::Error(3), (365, 473)),
        ] {
            let (x, y) = of(&color, id).center();
            let got = ((x * 1.25).round() as i32, (y * 1.25).round() as i32);
            let near = (got.0 - want.0).abs() <= 1 && (got.1 - want.1).abs() <= 1;
            assert!(near, "{id:?}: {got:?} and not {want:?}");
        }
        let first = of(&shape, Id::PieceBack(order[0]));
        let last = of(&shape, Id::PieceForward(order[5]));
        assert_eq!((first.x * 1.25).round(), 30.0);
        assert_eq!((last.right() * 1.25).round(), 531.0);
        assert_eq!((shape.reach, color.reach), (0.0, 0.0), "all of it is seen");
    }

    #[test]
    fn a_narrow_and_tall_window_is_filled() {
        for page in [Page::Shape, Page::Color] {
            let layout = layout(&facts(772.0, 964.0, page));
            assert_eq!(layout.reach, 0.0);
            assert_eq!(layout.viewport.y, 964.0 - EDGE - CARDS);
            if page == Page::Shape {
                let last = layout.cards.iter().map(|c| c.bottom()).fold(0.0, f32::max);
                assert_eq!(last, 964.0 - EDGE);
            }
        }
    }

    #[test]
    fn in_a_small_window_the_cards_move() {
        let mut facts = facts(560.0, 720.0, Page::Shape);
        let still = layout(&facts);
        assert!(!still.wide && still.terminal.h == 172.0);
        assert!(still.reach > 0.0);
        let to = still.scroll_to(Id::Spacing);
        assert!(to > 0.0 && to <= still.reach);
        facts.scroll = to;
        let moved = layout(&facts);
        let rect = moved.rect(Id::Spacing).unwrap();
        assert!(rect.bottom() <= 720.0 - EDGE + 0.01, "{rect:?}");
        assert_eq!(moved.at(rect.x + 1.0, rect.y + 1.0), Some(Id::Spacing));
        // What went under the tabs does not answer.
        assert_eq!(moved.rect(Id::Close), still.rect(Id::Close));
        let (x, y) = moved.fixed[2].rect.center();
        assert_eq!(moved.at(x, y), Some(Id::Tab(Page::Shape)));
        facts.scroll = 1e6;
        assert_eq!(layout(&facts).scroll, still.reach);
    }
}
