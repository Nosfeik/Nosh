//! The command first, always in the same column, and everything else at the
//! right, which yields as you type. Only over SSH is there something before
//! the command: if it moved, this is not your machine.

use super::{Drawn, GAP, Pen, Yielding, turn};
use nosh_config::section::Piece;

pub(super) fn draw(pen: &Pen<'_>) -> Drawn {
    let mut left = pen.start();
    let remote = pen.remote();
    if !remote.is_empty() {
        left.add(remote);
        left.space(GAP);
    }
    let mut pieces = vec![(turn::JOBS, pen.loose_jobs(), None)];
    pieces.extend(pen.config.pieces.iter().filter_map(|piece| {
        Some(match piece {
            Piece::Result => (turn::RESULT, pen.result(), None),
            Piece::Machine if pen.facts.remote.is_some() => return None,
            Piece::Machine => (turn::MACHINE, pen.machine(), None),
            Piece::Dir => {
                let (path, last) = (pen.small_path(26), pen.small_folder(26));
                let shrinks = path != last;
                (turn::DIR, path, shrinks.then_some(last))
            }
            Piece::Git => (turn::GIT, pen.git(24), None),
            Piece::Vpn => (pen.tunnel_turn(), pen.tunnel(), None),
            Piece::Target => (turn::TARGET, pen.target(), None),
        })
    }));
    Drawn {
        left,
        right: Yielding { pieces }.steps(pen),
        ..Drawn::default()
    }
}
