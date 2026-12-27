//! The line of the command: with everything at its sides, or with only what
//! starts it when the rest has a line of its own.

use super::blocks::{Block, Facing, LAST};
use super::{GAP, Pen, Room, Spot};
use crate::text::Text;
use nosh_config::Token;
use nosh_config::section::shape::{Rows, Sign};
use nosh_config::section::{Piece, piece::Side};

/// What goes before the command, and what goes at its right in each step.
pub(super) fn draw(pen: &Pen<'_>) -> (Text, Vec<Text>) {
    match pen.shape.rows {
        Rows::One => {
            let mut blocks = vec![Block::loose(pen.loose_jobs(), Token::Accent)];
            blocks.retain(|b| !b.text.is_empty());
            blocks.extend(beside(pen, Side::Right));
            (before(pen), steps(pen, blocks))
        }
        rows => {
            let mut left = pen.left_frame(rows == Rows::Below);
            if rows == Rows::Below && pen.has_mark() {
                left.add(pen.mark());
                left.space(1);
            }
            left.add(first(pen, left.width()));
            if pen.shape.sign == Sign::Arrow {
                left.add(pen.arrow());
            } else if left.is_empty() {
                left.space(2);
            }
            let mut right = steps(pen, beside(pen, Side::Beside).collect());
            let frame = pen.right_frame(rows == Rows::Below);
            if !frame.is_empty() {
                for step in &mut right {
                    step.add(frame.clone());
                }
                right.push(frame);
            }
            (left, right)
        }
    }
}

/// The pieces before the command in its own line, as many as leave more than
/// half of it to write in.
fn first(pen: &Pen<'_>, taken: usize) -> Text {
    let room = (pen.canvas.columns / 2).saturating_sub(taken);
    let mut blocks: Vec<Block> = pen
        .pieces(Side::Before)
        .filter_map(|piece| pen.block(piece, Room::whole(Spot::Beside)))
        .collect();
    loop {
        let mut line = pen.train(&blocks, Facing::Right, 1);
        if blocks.is_empty() || line.width() < room {
            if !line.is_empty() {
                line.space(1);
            }
            return line;
        }
        let least = (0..blocks.len()).min_by_key(|at| blocks[*at].turn(false));
        blocks.remove(least.unwrap_or(0));
    }
}

fn beside<'a>(pen: &'a Pen<'_>, side: Side) -> impl Iterator<Item = Block> + 'a {
    pen.pieces(side)
        .filter_map(|piece| pen.block(piece, Room::whole(Spot::Beside)))
}

/// Every step from all of the pieces to only one: the one with the lowest turn
/// shrinks, if it can, and then goes.
fn steps(pen: &Pen<'_>, mut blocks: Vec<Block>) -> Vec<Text> {
    let mut steps = Vec::new();
    let mut shrunk: Vec<Piece> = Vec::new();
    while !blocks.is_empty() {
        steps.push(pen.train(&blocks, Facing::Left, GAP));
        let first = (0..blocks.len()).min_by_key(|at| blocks[*at].turn(false));
        let Some(first) = first else { break };
        let shorter = blocks[first].piece.filter(|p| !shrunk.contains(p));
        let shorter = shorter.and_then(|piece| {
            shrunk.push(piece);
            let block = pen.block(piece, Room::short(Spot::Beside))?;
            (block.text != blocks[first].text).then_some(block)
        });
        match shorter {
            Some(block) => blocks[first] = block,
            None => {
                blocks.remove(first);
            }
        }
    }
    steps
}

/// The mark, over SSH who one is, the pieces of the left and `❯`.
fn before(pen: &Pen<'_>) -> Text {
    let sign = pen.shape.sign == Sign::Arrow;
    let mut start = pen.left_frame(true);
    start.add(if sign { pen.lead() } else { pen.start() });
    let remote = pen.remote();
    if !remote.is_empty() {
        start.add(match pen.filled() {
            true => pen.train(&[Block::remote(remote)], Facing::Right, 1),
            false => remote,
        });
        start.space(if sign { 1 } else { GAP });
    }
    let arrow = if sign { pen.arrow() } else { Text::default() };

    let columns = pen.canvas.columns;
    // In little room, with a target at the right, only where one is.
    let all: Vec<Piece> = pen.pieces(Side::Left).collect();
    let least = |piece: &Piece| {
        let kind = crate::piece::kind(*piece);
        *piece == Piece::Dir || kind.row.is_none()
    };
    // And what is wrong, as that the way to it is not there any more.
    let turns: Vec<(Piece, bool, u8)> = all
        .iter()
        .filter_map(|piece| {
            let block = pen.block(*piece, Room::whole(Spot::Before(0)))?;
            Some((*piece, block.wrong(), block.turn(false)?))
        })
        .collect();
    let of = |piece: &Piece| turns.iter().find(|t| t.0 == *piece);
    let wrong = |piece: &Piece| of(piece).is_some_and(|t| t.1);
    let turn = |piece: &Piece| of(piece).map_or(0, |t| t.2);
    let there: Vec<Piece> = all
        .into_iter()
        .filter(|p| !pen.narrow() || pen.facts.target.is_none() || least(p) || wrong(p))
        .collect();
    let draw = |pieces: &[Piece], free: usize, short: bool| {
        let blocks: Vec<Block> = pieces
            .iter()
            .filter_map(|piece| {
                pen.block(
                    *piece,
                    Room {
                        spot: Spot::Before(free),
                        short: short && (*piece == Piece::Dir || !pen.as_ever()),
                    },
                )
            })
            .collect();
        // Without `❯`, only the air says where the command starts.
        let air = if sign { 1 } else { GAP };
        let mut line = pen.train(&blocks, Facing::Right, air);
        if !line.is_empty() {
            line.space(air);
        }
        line
    };
    let whole = |middle: Text| {
        let mut line = start.clone();
        line.add(middle);
        line.add(arrow.clone());
        line
    };

    // The folder has what the others leave, without coming too close to the
    // middle of the line.
    let mut others = there.clone();
    others.retain(|p| *p != Piece::Dir);
    let around = start.width() + draw(&others, 0, false).width() + arrow.width();
    let free = columns.saturating_sub(40.max(columns / 2) + around + 3);
    // What is left to write in: a name too long, or a window too small, must
    // not push the command out of sight.
    let press = pressing(pen);
    let room = columns.saturating_sub((columns / 3).min(24).max(press));

    let line = whole(draw(&there, free, false));
    if line.width() <= room {
        return line;
    }
    // Then only the last folder, then the others go by turns, and at the end
    // the folder loses its middle.
    let mut left = there;
    loop {
        let line = whole(draw(&left, usize::MAX, true));
        if line.width() <= room {
            return line;
        }
        let next = left
            .iter()
            .filter(|p| !least(p) && !wrong(p))
            .min_by_key(|p| turn(p))
            .copied();
        match next {
            Some(piece) => left.retain(|p| *p != piece),
            None => break,
        }
    }
    // And at the very end, what is wrong; before it, even the folder.
    let press = !pen.as_ever() && (press > 0 || left.iter().any(wrong));
    loop {
        let others = left.iter().filter(|p| **p != Piece::Dir).count();
        let around = whole(draw(&left, 0, true)).width();
        let around = if others == left.len() { room } else { around };
        let line = whole(draw(&left, room.saturating_sub(around).max(8), true));
        let folder = left.iter().find(|p| press && **p == Piece::Dir);
        let next = folder.or_else(|| left.iter().filter(|p| wrong(p)).min_by_key(|p| turn(p)));
        match next.copied() {
            Some(piece) if line.width() > room => left.retain(|p| *p != piece),
            _ => return line,
        }
    }
}

/// What the left has to leave for the right, if something is wrong there: that,
/// and what never goes.
fn pressing(pen: &Pen<'_>) -> usize {
    let mut blocks: Vec<Block> = beside(pen, Side::Right).collect();
    if pen.as_ever() || !blocks.iter().any(Block::wrong) {
        return 0;
    }
    blocks.retain(|b| b.turn(false).is_some_and(|turn| turn > LAST));
    pen.train(&blocks, Facing::Left, GAP).width() + GAP + pen.canvas.indent
}
