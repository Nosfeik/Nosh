//! The classic one: the mark, the folder, git and `❯` in one line. The rest
//! goes at the right, and yields as you type.

use super::{BRANCH, Drawn, MINE, Pen, SHORT_PATH, Yielding, turn};
use crate::text::Text;
use nosh_config::section::{Mark, Piece};

/// The mark. In a container, with the logo, the box is its mark.
pub(super) fn mark(pen: &Pen<'_>) -> Text {
    let boxed = pen.facts.container.is_some() && pen.has(Piece::Machine);
    if !pen.canvas.pictures {
        return Text::default();
    }
    match pen.config.mark {
        Mark::Ghost => pen.start(),
        Mark::Logo if boxed => pen.text("\u{f1b2} ", MINE),
        Mark::Logo => pen.start(),
        Mark::None => Text::default(),
    }
}

pub(super) fn draw(pen: &Pen<'_>) -> Drawn {
    let facts = pen.facts;
    let mut start = mark(pen);
    let remote = pen.remote();
    if !remote.is_empty() {
        start.add(remote);
        start.space(1);
    }
    let word = match &facts.container {
        Some(name) if facts.remote.is_none() && pen.has(Piece::Machine) => pen.text(name, MINE),
        _ => Text::default(),
    };
    let git = if pen.has(Piece::Git) && (!pen.narrow() || facts.target.is_none()) {
        pen.git(BRANCH)
    } else {
        Text::default()
    };
    let arrow = pen.arrow();
    let taken = |t: &Text| if t.is_empty() { 0 } else { t.width() + 1 };

    let columns = pen.canvas.columns;
    let around = start.width() + taken(&word) + taken(&git) + arrow.width();
    let free = columns.saturating_sub(40.max(columns / 2) + around + 3);
    let path = pen.path(free);
    let whole = pen.path(usize::MAX).cells;
    let path = if pen.narrow() && whole > SHORT_PATH {
        pen.last_folder()
    } else {
        path
    };

    // What is left to write in: a name too long, or a window too small, must
    // not push the command out of sight.
    let least = (columns / 3).min(24);
    let assemble = |git: &Text, dir: Text| {
        let mut line = start.clone();
        for piece in &pen.config.pieces {
            let text = match piece {
                Piece::Machine => word.clone(),
                Piece::Dir => {
                    let mut text = pen.place();
                    text.add(dir.clone());
                    text
                }
                Piece::Git => git.clone(),
                _ => continue,
            };
            if !text.is_empty() {
                line.add(text);
                line.space(1);
            }
        }
        line.add(arrow.clone());
        line
    };
    let none = Text::default();
    let tries: [&dyn Fn() -> Text; 4] = [
        &|| assemble(&git, path.text.clone()),
        &|| assemble(&git, pen.last_folder().text),
        &|| assemble(&none, pen.last_folder().text),
        &|| {
            let around = assemble(&none, Text::default()).width();
            let most = columns.saturating_sub(least + around).max(8);
            assemble(&none, pen.cut_folder(most))
        },
    ];
    let mut left = Text::default();
    for attempt in tries {
        left = attempt();
        if left.width() + least <= columns {
            break;
        }
    }

    let mut pieces = vec![(turn::JOBS, pen.loose_jobs(), None)];
    pieces.extend(pen.config.pieces.iter().filter_map(|piece| match piece {
        Piece::Result => Some((turn::RESULT, pen.result(), None)),
        Piece::Vpn => Some((pen.tunnel_turn(), pen.tunnel(), None)),
        Piece::Target => Some((turn::TARGET, pen.target(), None)),
        _ => None,
    }));
    Drawn {
        left,
        right: Yielding { pieces }.steps(pen),
        ..Drawn::default()
    }
}
