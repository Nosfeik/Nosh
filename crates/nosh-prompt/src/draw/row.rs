//! The line without the command: over it, or under it until Enter. It goes
//! from side to side, and what does not fit goes, first what matters less.

use super::blocks::{Block, Facing, LAST};
use super::{GAP, Pen, Room, Spot};
use crate::facts::Tunnel;
use crate::text::{Ink, Text};
use nosh_config::Token;
use nosh_config::section::shape::{Fill, Gap, Rows};
use nosh_config::section::{Piece, piece::Side};

const BAND: Token = Token::Box;

pub(super) fn draw(pen: &Pen<'_>) -> Text {
    let band = pen.shape.fill == Fill::Band;
    let pen = &Pen {
        band: band.then_some(BAND),
        thread: pen.shape.gap,
        ..*pen
    };
    let columns = pen.canvas.columns;
    let above = pen.shape.rows == Rows::Above;

    let edge = |shape: &str| {
        if shape.is_empty() {
            pen.gap(1)
        } else {
            Text::of(shape, Ink::new(BAND))
        }
    };
    let (mut line, mut last) = (Text::default(), Text::default());
    if band {
        line.add(edge(pen.beginning()));
        line.add(pen.gap(1));
        last.add(pen.gap(1));
        last.add(edge(pen.end()));
    }
    if pen.bare {
        line.space(2);
        last.space(2);
    }
    line.add(pen.left_frame(above));
    last.add(pen.right_frame(above));
    if above && pen.has_mark() {
        line.add(pen.mark());
        line.add(pen.gap(1));
    }
    if !above && line.is_empty() {
        // Under what is written.
        line.space(3);
    }

    let used = line.width() + last.width();
    let (left, right) = sides(pen, columns.saturating_sub(used + GAP));
    line.add(left);
    if right.is_empty() && !band && pen.shape.gap == Gap::Line {
        // Nothing stands between the line and its corner.
        last = pen.right_corner(above);
    }
    if !right.is_empty() || !last.is_empty() {
        let used = line.width() + right.width() + last.width();
        let cells = columns.saturating_sub(used);
        line.add(filler(pen, cells, !right.is_empty()));
        line.add(right);
        line.add(last);
    }
    line
}

/// What goes between the two sides. `more`: there is something at the right,
/// which needs its air.
fn filler(pen: &Pen<'_>, cells: usize, more: bool) -> Text {
    let ink = Ink::new(Token::Frame);
    let long = cells.saturating_sub(1 + usize::from(more));
    let text = match (pen.shape.gap, pen.pictures()) {
        (Gap::Blank, _) => return pen.gap(cells),
        _ if cells < 3 => return pen.gap(cells),
        // One cell yes and one no, for the ghost to eat them. They are counted
        // from the right, and so they stay in their place as the folder grows.
        (Gap::Dots, pictures) => {
            let dot = if pictures { '·' } else { '.' };
            let one = |at: usize| if at.is_multiple_of(2) { dot } else { ' ' };
            (0..long).rev().map(one).collect::<String>()
        }
        (Gap::Line, true) => "─".repeat(long),
        (Gap::Line, false) => "-".repeat(long),
    };
    let mut line = pen.gap(1);
    line.add(pen.text(&text, ink));
    line.add(pen.gap(usize::from(more)));
    line
}

/// What a line without room does to a piece.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Shrinks(Piece),
    Goes(Piece),
}

/// The two ends of the line, in `room` cells.
fn sides(pen: &Pen<'_>, room: usize) -> (Text, Text) {
    // Over SSH it is said even if the piece is not wanted.
    let remote = if pen.has(Piece::Machine) {
        Text::default()
    } else {
        pen.remote()
    };
    let mut left = vec![Block::remote(remote)];
    let mut right = vec![Block::loose(pen.jobs(), Token::Accent)];
    for blocks in [&mut left, &mut right] {
        blocks.retain(|b| !b.text.is_empty());
    }
    let block = |piece, short| {
        let spot = Spot::Row;
        pen.block(piece, Room { spot, short })
    };
    left.extend(pen.pieces(Side::Left).filter_map(|p| block(p, false)));
    right.extend(pen.pieces(Side::Right).filter_map(|p| block(p, false)));

    // In little room, the first ones to go are not even tried.
    if pen.narrow() {
        for blocks in [&mut left, &mut right] {
            blocks.retain(|b| b.turn(true).is_none_or(|turn| turn > FIRST));
        }
    }
    let mut order: Vec<((u8, u8), Step)> = Vec::new();
    for block in left.iter().chain(&right) {
        let (Some(piece), Some(turn)) = (block.piece, block.turn(true)) else {
            continue;
        };
        let own = crate::piece::kind(piece).turn;
        let folder = piece == Piece::Dir;
        let (shrinks, goes) = if pen.as_ever() {
            // Without an address to give way, the folder is the first one to.
            let first = folder && !matches!(pen.facts.tunnel, Tunnel::Up(_));
            let last = if folder { LAST + turn } else { turn };
            ((if first { 0 } else { own }, 0), (last, 1))
        } else {
            // What matters least goes. Then all shrink before any other goes:
            // the folder at the end, which is the last of what informs too.
            let shrinks = match own {
                _ if folder => (FIRST + 1, LAST),
                0..=FIRST => (own, 0),
                _ => (FIRST + 1, own),
            };
            (shrinks, (if folder { LAST - 1 } else { turn }, 1))
        };
        order.push((shrinks, Step::Shrinks(piece)));
        order.push((goes, Step::Goes(piece)));
    }
    order.sort_by_key(|(turn, _)| *turn);
    let mut order = order.into_iter();
    loop {
        let sides = (
            pen.train(&left, Facing::Right, GAP),
            pen.train(&right, Facing::Left, GAP),
        );
        if sides.0.width() + sides.1.width() <= room {
            return sides;
        }
        let Some((_, step)) = order.next() else {
            return sides;
        };
        for blocks in [&mut left, &mut right] {
            match step {
                Step::Goes(piece) => blocks.retain(|b| b.piece != Some(piece)),
                Step::Shrinks(piece) => {
                    let mine = blocks.iter_mut().find(|b| b.piece == Some(piece));
                    if let (Some(old), Some(new)) = (mine, block(piece, true)) {
                        *old = new;
                    }
                }
            }
        }
    }
}

/// The turns up to this one go at once in a narrow window.
const FIRST: u8 = 10;
