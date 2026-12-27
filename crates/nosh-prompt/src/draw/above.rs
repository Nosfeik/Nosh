//! A band from side to side with everything, and the command under it. The
//! target is always there, however long the command is.

use super::{Drawn, Pen};
use crate::facts::Tunnel;
use crate::text::{Ink, Text};
use nosh_config::Token;
use nosh_config::section::Piece;

const BAND: Token = Token::Box;

pub(super) fn draw(pen: &Pen<'_>) -> Drawn {
    let pen = Pen {
        band: Some(BAND),
        ..*pen
    };
    let columns = pen.canvas.columns;
    let end = |shape: &str| {
        if pen.canvas.pictures {
            Text::of(shape, Ink::new(BAND))
        } else {
            pen.gap(1)
        }
    };
    let mut start = pen.mark();
    start.add(pen.gap(1));
    let (left, right) = sides(&pen, columns.saturating_sub(4 + start.width() + 2), 26);

    let mut line = end("\u{e0b6}");
    line.add(pen.gap(1));
    line.add(start);
    line.add(left);
    let used = line.width() + right.width() + 2;
    line.add(pen.gap(columns.saturating_sub(used)));
    line.add(right);
    line.add(pen.gap(1));
    line.add(end("\u{e0b4}"));
    Drawn {
        above: Some(line),
        left: Text::blank(2),
        ..Drawn::default()
    }
}

/// The two ends of a line with everything, in `room` cells: what does not fit
/// goes, first what matters less.
pub(super) fn sides(pen: &Pen<'_>, room: usize, path: usize) -> (Text, Text) {
    let healthy = matches!(pen.facts.tunnel, Tunnel::Up(_));
    let mut gone: Vec<Piece> = Vec::new();
    if pen.narrow() && healthy {
        gone.push(Piece::Vpn);
    }
    let build = |gone: &[Piece], last: bool| {
        let pieces = || pen.config.pieces.iter().filter(|p| !gone.contains(p));
        // Over SSH it is said even if the piece is not wanted.
        let remote = (!pen.has(Piece::Machine)).then(|| pen.remote());
        let left = remote.into_iter().chain(pieces().filter_map(|p| match p {
            Piece::Machine => Some(pen.machine()),
            Piece::Dir if last => Some(pen.small_folder(path)),
            Piece::Dir => Some(pen.small_path(path)),
            Piece::Git => Some(pen.git(if pen.narrow() { 14 } else { 24 })),
            _ => None,
        }));
        let jobs = [pen.jobs()].into_iter();
        let right = jobs.chain(pieces().filter_map(|p| match p {
            Piece::Result => Some(pen.result()),
            Piece::Vpn => Some(pen.tunnel()),
            Piece::Target => Some(pen.target()),
            _ => None,
        }));
        (pen.join(left, 2), pen.join(right, 2))
    };
    let mut last = false;
    let mut order = [
        healthy.then_some(Piece::Vpn),
        Some(Piece::Git),
        None,
        Some(Piece::Result),
        Some(Piece::Dir),
        Some(Piece::Vpn),
    ]
    .into_iter();
    loop {
        let (left, right) = build(&gone, last);
        if left.width() + right.width() <= room {
            return (left, right);
        }
        match order.next() {
            Some(Some(piece)) => gone.push(piece),
            Some(None) => last = true,
            None => return (left, right),
        }
    }
}
