//! The prompt in the terminal of the window: which letters are of each piece,
//! where they are, and where they are coming from.
//!
//! A row is cut in [`Seg`]s: a piece, what goes between two, the sign, the
//! command. When the prompt is another one, the segments that are in both go
//! from one place to the other, and the rest come and go.

use crate::anim::{FLY, MOVE, Motion, QUICK, Tween};
use crate::canvas::Canvas;
use crate::fonts::{Cell, Fonts};
use crate::look::Tones;
use crate::terminal::{BLANK, Glyph, private, read, write};
use nosh_config::Color;
use nosh_config::section::Piece;
use nosh_preview::Row;
use std::collections::HashMap;

/// What tells a segment in one prompt and in the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Key {
    /// The background from side to side of a row.
    Band(usize),
    /// A row that is not of the prompt.
    Line(usize),
    /// What is after a piece and is of none: a divider, a frame. In which row,
    /// and which of them.
    After(Option<Piece>, usize, usize),
    Sign,
    Command,
    Piece(Piece),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Seg {
    pub key: Key,
    /// In pixels, from the corner of the terminal.
    pub x: i32,
    pub y: i32,
    pub cells: Vec<Glyph>,
    /// It is only there for something else to be seen: nobody has turned it on.
    pub guest: bool,
}

/// How much of a guest is seen.
const FAINT: f32 = 0.45;

impl Seg {
    fn seen(&self) -> f32 {
        if self.guest { FAINT } else { 1.0 }
    }
}

/// On its way.
#[derive(Debug, Clone, Copy)]
struct Flight {
    x: Tween,
    y: Tween,
    seen: Tween,
}

impl Flight {
    fn done(&self, now: f64) -> bool {
        self.x.done(now) && self.y.done(now) && self.seen.done(now)
    }
}

/// One that is not there any more, or has other letters now.
#[derive(Debug, Clone)]
struct Gone {
    seg: Seg,
    cell: Cell,
    flight: Flight,
    /// What took its place says the same in another color: it is under it
    /// until that is whole, so that nothing is ever seen through.
    under: bool,
}

#[derive(Debug, Default)]
pub struct Stage {
    pub segs: Vec<Seg>,
    pub cell: Option<Cell>,
    flights: HashMap<Key, Flight>,
    gone: Vec<Gone>,
}

/// What a background starts or ends with.
fn cap(c: char) -> bool {
    matches!(c, '▐' | '▌' | '░' | '▒' | '▓' | '\u{e0b0}'..='\u{e0bf}')
}

/// The cells of a piece with its background: the blanks at its sides and its
/// ends, which go where it goes.
fn whole(
    cells: &[Glyph],
    (start, end): (usize, usize),
    (least, most): (usize, usize),
) -> (usize, usize) {
    let (mut start, mut end) = (start, end.min(cells.len()));
    let mine = cells[start..end].iter().map(|g| g.bg);
    let Some(bg) = mine.into_iter().find(|bg| *bg != Color::Default) else {
        return (start, end);
    };
    let blank = |g: &Glyph| g.c == ' ' && g.bg == bg;
    let edge = |g: &Glyph| cap(g.c) && g.fg == bg && g.bg == Color::Default;
    for is in [&blank as &dyn Fn(&Glyph) -> bool, &edge] {
        while start > least && is(&cells[start - 1]) {
            start -= 1;
        }
        while end < most.min(cells.len()) && is(&cells[end]) {
            end += 1;
        }
    }
    (start, end)
}

/// Cuts the rows of a prompt. `corner` is where the first one starts, and
/// `typed` how many cells the command has.
pub fn cut(rows: &[Row], cell: Cell, corner: (i32, i32), typed: usize) -> Vec<Seg> {
    let mut all = Vec::new();
    for (n, row) in rows.iter().enumerate() {
        let mut cells = read(&row.text);
        let y = corner.1 + n as i32 * cell.height;
        let mut push = |key, at: usize, cells: Vec<Glyph>| {
            all.push(Seg {
                key,
                x: corner.0 + at as i32 * cell.width,
                y,
                cells,
                guest: false,
            });
        };
        if let Some(band) = band(&mut cells) {
            push(Key::Band(n), 0, band);
        }
        // Whose each cell is.
        let mut taken: Vec<(Key, usize, usize)> = Vec::new();
        for (at, (piece, range)) in row.pieces.iter().enumerate() {
            let least = taken.last().map_or(0, |t| t.2);
            let most = row
                .pieces
                .get(at + 1)
                .map_or(cells.len(), |next| next.1.start);
            let most = match row.command {
                Some(command) if range.start < command => most.min(command),
                _ => most,
            };
            if range.start >= cells.len() {
                continue;
            }
            let (start, end) = whole(&cells, (range.start, range.end), (least, most));
            taken.push((Key::Piece(*piece), start, end));
        }
        if let Some(command) = row.command {
            taken.push((Key::Command, command, (command + typed).min(cells.len())));
            taken.sort_by_key(|t| t.1);
        }
        let (mut at, mut last) = (0, None);
        for (key, start, end) in
            taken
                .iter()
                .copied()
                .chain([(Key::Line(usize::MAX), cells.len(), cells.len())])
        {
            let sign = key == Key::Command;
            for (which, (from, to)) in loose(&cells, at, start).into_iter().rev().enumerate() {
                let key = if sign && which == 0 {
                    Key::Sign
                } else {
                    Key::After(last, n, which)
                };
                push(key, from, cells[from..to].to_vec());
            }
            if start < end {
                push(key, start, cells[start..end].to_vec());
            }
            if let Key::Piece(piece) = key {
                last = Some(piece);
            }
            at = end.max(at);
        }
    }
    all
}

/// The stretches with something in them, apart if there are two blanks or more
/// between them.
fn loose(cells: &[Glyph], from: usize, to: usize) -> Vec<(usize, usize)> {
    let mut all: Vec<(usize, usize)> = Vec::new();
    for at in (from..to.min(cells.len())).filter(|at| !cells[*at].blank()) {
        match all.last_mut() {
            Some((_, end)) if at - *end < 2 => *end = at + 1,
            _ => all.push((at, at + 1)),
        }
    }
    all
}

/// Takes out of a row the background it has from side to side, if it has one:
/// it does not move with the pieces.
fn band(cells: &mut [Glyph]) -> Option<Vec<Glyph>> {
    let middle = cells.get(cells.len() / 2)?.bg;
    let count = cells.iter().filter(|g| g.bg == middle).count();
    if middle == Color::Default || count * 3 < cells.len() * 2 {
        return None;
    }
    let mut band = Vec::new();
    for glyph in cells {
        if cap(glyph.c) && glyph.fg == middle {
            band.push(std::mem::replace(glyph, BLANK));
        } else {
            band.push(Glyph {
                bg: middle,
                ..BLANK
            });
            if glyph.bg == middle {
                glyph.bg = Color::Default;
            }
        }
    }
    Some(band)
}

/// How many lines a prompt has, and in which one the command is.
fn lines(segs: &[Seg]) -> (usize, Option<usize>) {
    let mine = segs
        .iter()
        .filter(|s| matches!(s.key, Key::Piece(_) | Key::Sign | Key::Command));
    let mut rows: Vec<i32> = mine.map(|s| s.y).collect();
    rows.sort_unstable();
    rows.dedup();
    let command = segs.iter().find(|s| s.key == Key::Command);
    let at = command.and_then(|c| rows.iter().position(|y| *y == c.y));
    (rows.len(), at)
}

impl Stage {
    /// Another prompt. A piece in `from` comes from there.
    pub fn show(
        &mut self,
        new: Vec<Seg>,
        cell: Cell,
        motion: &Motion,
        from: &HashMap<Piece, (f32, f32)>,
    ) {
        let now = motion.now;
        let old = std::mem::replace(&mut self.segs, new);
        let old_cell = self.cell.replace(cell);
        if motion.still || old_cell.is_none() {
            self.gone.clear();
            self.flights.clear();
            for seg in &self.segs {
                self.flights.insert(seg.key, Flight::at(seg));
            }
            return;
        }
        let bigger = old_cell != Some(cell);
        // The command goes to another line: it does not cross the pieces on its
        // way, it is there once they have made room.
        let turned = lines(&old) != lines(&self.segs);
        let jumps = |key: Key| turned && matches!(key, Key::Sign | Key::Command);
        for seg in old {
            if jumps(seg.key) {
                continue;
            }
            let Some(flight) = self.flights.get(&seg.key).copied() else {
                continue;
            };
            let next = self.segs.iter().find(|s| s.key == seg.key);
            let says = |cells: &[Glyph]| cells.iter().map(|g| g.c).collect::<String>();
            // What had a background and has none would be seen behind it.
            let bare = |s: &Seg| {
                let mut both = s.cells.iter().zip(&seg.cells);
                both.any(|(new, old)| new.bg == Color::Default && old.bg != Color::Default)
            };
            let under = next.is_some_and(|s| says(&s.cells) == says(&seg.cells) && !bare(s));
            // One text over another is read as none: the old one is under the
            // new one while it says the same, and else it is not there.
            if bigger || next.is_some_and(|s| s.cells == seg.cells || !under) {
                if next.is_none() {
                    self.flights.remove(&seg.key);
                }
                continue;
            }
            let mut flight = flight;
            flight.seen.aim(now, 0.0, QUICK);
            if let Some(next) = next {
                flight.x.aim(now, next.x as f32, MOVE);
                flight.y.aim(now, next.y as f32, MOVE);
            } else {
                self.flights.remove(&seg.key);
            }
            self.gone.push(Gone {
                seg,
                cell,
                flight,
                under,
            });
        }
        if bigger {
            self.gone.clear();
        }
        for seg in &self.segs {
            let (x, y) = (seg.x as f32, seg.y as f32);
            let gone = self.gone.iter().rposition(|g| g.seg.key == seg.key);
            if jumps(seg.key) {
                let mut flight = Flight::at(seg);
                flight.seen = Tween::at(0.0);
                let when = now + f64::from(MOVE) * 0.6;
                flight.seen.aim(when, seg.seen(), QUICK);
                self.flights.insert(seg.key, flight);
                continue;
            }
            if let Some(flight) = self.flights.get_mut(&seg.key) {
                flight.x.aim(now, x, MOVE);
                flight.y.aim(now, y, MOVE);
                if gone.is_some_and(|at| self.gone[at].flight.seen.value(now) > 0.99) {
                    flight.seen = Tween::at(0.0);
                }
                flight.seen.aim(now, seg.seen(), QUICK);
                continue;
            }
            let mut long = MOVE;
            // It had not finished leaving: it comes back from where it was.
            let mut flight = match gone {
                Some(at) => self.gone.remove(at).flight,
                None => {
                    let born = match seg.key {
                        Key::Piece(piece) => from.get(&piece).copied(),
                        _ => None,
                    };
                    if born.is_some() {
                        long = FLY;
                    }
                    let (fx, fy) = born.unwrap_or((x, y));
                    Flight {
                        x: Tween::at(fx),
                        y: Tween::at(fy),
                        seen: Tween::at(0.0),
                    }
                }
            };
            flight.x.aim(now, x, long);
            flight.y.aim(now, y, long);
            flight.seen.aim(now, seg.seen(), QUICK);
            self.flights.insert(seg.key, flight);
        }
    }

    /// It is another terminal: what was in the other one is not there, and
    /// nothing comes from where it was.
    pub fn renew(&mut self, motion: &Motion) {
        self.gone.clear();
        if motion.still {
            return;
        }
        for seg in &self.segs {
            let mut flight = Flight::at(seg);
            flight.seen = Tween::at(0.0);
            flight.seen.aim(motion.now, seg.seen(), QUICK);
            self.flights.insert(seg.key, flight);
        }
    }

    pub fn busy(&self, now: f64) -> bool {
        !self.gone.is_empty() || self.flights.values().any(|f| !f.done(now))
    }

    pub fn sweep(&mut self, now: f64) {
        self.gone.retain(|g| !g.flight.seen.done(now));
    }

    /// Where a segment is now.
    pub fn at(&self, key: Key, now: f64) -> Option<(f32, f32)> {
        let flight = self.flights.get(&key)?;
        Some((flight.x.value(now), flight.y.value(now)))
    }

    /// How much of it is seen now.
    pub fn seen(&self, key: Key, now: f64) -> f32 {
        self.flights.get(&key).map_or(0.0, |f| f.seen.value(now))
    }

    /// A piece that is held: it is where the hand is.
    pub fn hold(&mut self, piece: Piece, (x, y): (f32, f32)) {
        let held = Flight {
            x: Tween::at(x),
            y: Tween::at(y),
            seen: Tween::at(1.0),
        };
        self.flights.insert(Key::Piece(piece), held);
    }

    /// Let go: from there to where it belongs.
    pub fn let_go(&mut self, piece: Piece, now: f64) {
        let seg = self.segs.iter().find(|s| s.key == Key::Piece(piece));
        if let (Some(seg), Some(flight)) = (seg, self.flights.get_mut(&Key::Piece(piece))) {
            flight.x.aim(now, seg.x as f32, MOVE);
            flight.y.aim(now, seg.y as f32, MOVE);
        }
    }

    /// Let go out of the prompt: it goes where it is.
    pub fn let_fall(&mut self, piece: Piece, cells: Vec<Glyph>, motion: &Motion) {
        let key = Key::Piece(piece);
        self.gone.retain(|g| g.seg.key != key);
        let (Some(mut flight), Some(cell)) = (self.flights.remove(&key), self.cell) else {
            return;
        };
        if motion.still {
            return;
        }
        let now = motion.now;
        let (x, y) = (flight.x.value(now) as i32, flight.y.value(now) as i32);
        flight.y.aim(now, y as f32 + 16.0, QUICK);
        flight.seen.aim(now, 0.0, QUICK);
        self.gone.push(Gone {
            seg: Seg {
                key,
                x,
                y,
                cells,
                guest: false,
            },
            cell,
            flight,
            under: false,
        });
    }

    /// Where a piece goes, once all is still: its corner and how long it is.
    pub fn place(&self, piece: Piece) -> Option<(i32, i32, i32)> {
        let cell = self.cell?;
        let seg = self.segs.iter().find(|s| s.key == Key::Piece(piece))?;
        // The drawing at its start is there, the blanks at its end are not.
        let long = seg.cells.iter().rposition(|g| !g.blank())? as i32 + 1;
        Some((seg.x, seg.y, long * cell.width))
    }

    pub fn cells(&self, piece: Piece) -> Option<&[Glyph]> {
        let seg = self.segs.iter().find(|s| s.key == Key::Piece(piece))?;
        Some(&seg.cells)
    }

    /// The pieces that have not come into the terminal yet, which is so tall:
    /// they are over everything until then.
    pub fn draw_flying(
        &self,
        canvas: &mut Canvas<'_>,
        fonts: &mut Fonts,
        (corner, tall): ((i32, i32), i32),
        tones: &Tones,
        now: f64,
    ) {
        let Some(cell) = self.cell else { return };
        for seg in &self.segs {
            if let Some(flight) = self.flying(seg.key, tall, now) {
                let place = flight.place(corner, now);
                canvas.faded(flight.seen.value(now), |c| {
                    write(c, fonts, &seg.cells, cell, place, tones);
                });
            }
        }
    }

    fn flying(&self, key: Key, tall: i32, now: f64) -> Option<&Flight> {
        let flight = self.flights.get(&key)?;
        let low = flight.y.value(now) as i32 + self.cell?.height;
        (matches!(key, Key::Piece(_)) && low > tall).then_some(flight)
    }

    /// Draws it with its corner at a place. Of the command, only the first
    /// `typed` letters. One that is `held` is drawn apart.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        canvas: &mut Canvas<'_>,
        fonts: &mut Fonts,
        corner: (i32, i32),
        tones: &Tones,
        now: f64,
        (typed, held): (usize, Option<Piece>),
        tall: i32,
    ) {
        let Some(cell) = self.cell else { return };
        let layer = |key: Key| match key {
            Key::Band(_) => 0,
            Key::Piece(_) => 2,
            _ => 1,
        };
        for level in 0..3 {
            let gone = self.gone.iter().filter(|g| layer(g.seg.key) == level);
            for one in gone.filter(|g| Some(g.seg.key) != held.map(Key::Piece)) {
                let seen = if one.under {
                    1.0
                } else {
                    one.flight.seen.value(now)
                };
                let place = one.flight.place(corner, now);
                canvas.faded(seen, |c| {
                    write(c, fonts, &one.seg.cells, one.cell, place, tones);
                });
            }
            for seg in self.segs.iter().filter(|s| layer(s.key) == level) {
                let apart = self.flying(seg.key, tall, now).is_some();
                if apart || Some(seg.key) == held.map(Key::Piece) {
                    continue;
                }
                let Some(flight) = self.flights.get(&seg.key) else {
                    continue;
                };
                let long = match seg.key {
                    Key::Command => typed.min(seg.cells.len()),
                    _ => seg.cells.len(),
                };
                let place = flight.place(corner, now);
                canvas.faded(flight.seen.value(now), |c| {
                    write(c, fonts, &seg.cells[..long], cell, place, tones);
                });
            }
        }
    }
}

impl Flight {
    fn at(seg: &Seg) -> Self {
        Self {
            x: Tween::at(seg.x as f32),
            y: Tween::at(seg.y as f32),
            seen: Tween::at(seg.seen()),
        }
    }

    fn place(&self, corner: (i32, i32), now: f64) -> (i32, i32) {
        let (x, y) = (self.x.value(now), self.y.value(now));
        (corner.0 + x.round() as i32, corner.1 + y.round() as i32)
    }
}

/// A prompt that is longer than the terminal goes on in the next row, as long
/// as `right` lets it, each piece whole. Only for a window this small: the
/// shell would leave pieces out, and here all of them have to be at hand.
pub fn wrap(segs: &mut [Seg], cell: Cell, (left, right): (i32, i32)) {
    let mut rows: Vec<i32> = segs.iter().map(|s| s.y).collect();
    rows.sort_unstable();
    rows.dedup();
    let mut down = 0;
    for row in rows {
        let mut mine: Vec<&mut Seg> = segs.iter_mut().filter(|s| s.y == row).collect();
        mine.sort_by_key(|s| s.x);
        let (mut end, mut before) = (left, None);
        for seg in mine {
            let long = seg.cells.len() as i32 * cell.width;
            // As far from the one before as it was, and no more than two cells.
            let air = before.map_or(0, |last: i32| (seg.x - last).clamp(0, 2 * cell.width));
            before = Some(seg.x + long);
            if end + air + long > right && end > left {
                down += cell.height;
                end = left;
            } else {
                end += air;
            }
            seg.x = end;
            seg.y = row + down;
            end += long;
        }
    }
}

/// How many cells a row of letters takes when it is drawn alone: the drawings
/// of the font take two.
pub fn long(cells: &[Glyph]) -> usize {
    let extra = cells.last().is_some_and(|g| private(g.c));
    cells.len() + usize::from(extra)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: Cell = Cell {
        size: 10.0,
        width: 10,
        height: 20,
        base: 15,
    };

    fn row(text: &str, pieces: &[(Piece, std::ops::Range<usize>)], command: usize) -> Row {
        Row {
            text: text.to_owned(),
            pieces: pieces.to_vec(),
            command: Some(command),
        }
    }

    fn said(segs: &[Seg], key: Key) -> Option<String> {
        let seg = segs.iter().find(|s| s.key == key)?;
        Some(seg.cells.iter().map(|g| g.c).collect())
    }

    #[test]
    fn a_row_is_cut_in_what_moves() {
        let text = "@  ~/a | main ❯ ls -l      10.0.0.1";
        let pieces = [
            (Piece::Dir, 3..6),
            (Piece::Git, 9..13),
            (Piece::Target, 27..35),
        ];
        let segs = cut(&[row(text, &pieces, 16)], CELL, (5, 7), 5);
        let says = |key| said(&segs, key).unwrap_or_default();
        assert_eq!(says(Key::After(None, 0, 0)), "@");
        assert_eq!(says(Key::Piece(Piece::Dir)), "~/a");
        assert_eq!(says(Key::After(Some(Piece::Dir), 0, 0)), "|");
        assert_eq!(says(Key::Sign), "❯");
        assert_eq!(says(Key::Command), "ls -l");
        assert_eq!(says(Key::Piece(Piece::Target)), "10.0.0.1");
        let git = segs.iter().find(|s| s.key == Key::Piece(Piece::Git));
        assert_eq!(git.map(|s| (s.x, s.y)), Some((95, 7)));
    }

    /// A piece takes with it its background and its ends.
    #[test]
    fn a_background_goes_with_its_piece() {
        let text = "\x1b[34m\u{e0b6}\x1b[0;44m a \x1b[0;34m\u{e0b4}\x1b[0m \x1b[0;32m\u{e0b6}\x1b[0;42mb\x1b[0;32m\u{e0b4}\x1b[0m ls";
        let row = row(text, &[(Piece::Dir, 2..3), (Piece::Git, 7..8)], 10);
        let segs = cut(&[row], CELL, (0, 0), 2);
        assert_eq!(
            said(&segs, Key::Piece(Piece::Dir)).unwrap(),
            "\u{e0b6} a \u{e0b4}"
        );
        assert_eq!(
            said(&segs, Key::Piece(Piece::Git)).unwrap(),
            "\u{e0b6}b\u{e0b4}"
        );
        assert_eq!(segs.len(), 3, "nothing is left loose: {segs:?}");
    }

    #[test]
    fn what_stays_goes_and_what_leaves_fades() {
        let mut motion = Motion::default();
        let mut stage = Stage::default();
        let from = HashMap::new();
        let one = |text, pieces: &[_], command| cut(&[row(text, pieces, command)], CELL, (0, 0), 2);
        let alone = one("~/a ❯ ls", &[(Piece::Dir, 0..3)], 6);
        let two = one(
            "10.0 ~/a ❯ ls",
            &[(Piece::Vpn, 0..4), (Piece::Dir, 5..8)],
            11,
        );
        stage.show(alone.clone(), CELL, &motion, &from);
        assert!(!stage.busy(0.0), "the first one is there already");
        motion.now = 1.0;
        let born = HashMap::from([(Piece::Vpn, (300.0, 200.0))]);
        stage.show(two, CELL, &motion, &born);
        let dir = Key::Piece(Piece::Dir);
        assert_eq!(stage.at(dir, 1.0), Some((0.0, 0.0)), "without a jump");
        assert_eq!(stage.at(Key::Piece(Piece::Vpn), 1.0), Some((300.0, 200.0)));
        let half = stage.at(dir, 1.05).unwrap().0;
        assert!(half > 5.0 && half < 50.0, "{half}");
        // Back before it arrives, from where it is.
        motion.now = 1.05;
        stage.show(alone, CELL, &motion, &from);
        assert_eq!(stage.at(dir, 1.05).unwrap().0, half);
        assert!(stage.busy(1.1));
        // In a bigger letter nothing is seen twice.
        let mut other = stage.segs.clone();
        other.iter_mut().for_each(|s| s.x += 5);
        let big = Cell { width: 12, ..CELL };
        stage.show(other, big, &motion, &from);
        assert!(stage.gone.is_empty());
        stage.show(
            cut(
                &[row("~/a ❯ ls", &[(Piece::Dir, 0..3)], 6)],
                CELL,
                (0, 0),
                2,
            ),
            CELL,
            &motion,
            &from,
        );
        stage.sweep(1.5);
        assert!(!stage.busy(1.5));
        assert_eq!(stage.at(dir, 1.5), Some((0.0, 0.0)));
        // Held and let go: from the hand.
        stage.hold(Piece::Dir, (80.0, 60.0));
        stage.let_go(Piece::Dir, 2.0);
        assert_eq!(stage.at(dir, 2.0), Some((80.0, 60.0)));
        assert_eq!(stage.at(dir, 2.5), Some((0.0, 0.0)));
    }
}
