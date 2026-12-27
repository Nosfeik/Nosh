//! How the last command ended, when it was not well: its code, or the signal
//! that ended it. And how long it took, if there is no piece for that. Of a
//! pipeline, the settings can ask for the code of each part.

use super::dir::option;
use super::{Does, Group, Icon, Kind, Opt, State, Takes, Tones};
use crate::draw::{Pen, QUIET, Room, WRONG};
use crate::facts::{lasted, signal};
use crate::text::{Ink, Text};
use nosh_config::Token;
use nosh_config::section::Piece;
use nosh_config::section::piece::Show;

pub const KIND: Kind = Kind {
    title: ["Resultado", "Result"],
    group: Group::Shell,
    does: Does::Draw(draw),
    icon: Icon::new(""),
    tones: Tones::new(Token::Dim),
    turn: 50,
    row: Some(50),
    stays: 50,
    options: &[
        Opt::new("pipe", ["Todo el tubo", "Whole pipe"], Takes::Flag, "false"),
        Opt::new(
            "signals",
            ["Nombre de la señal", "Name of the signal"],
            Takes::Flag,
            "true",
        ),
    ],
    sample: "× 1",
    ..Kind::NEW
};

/// What ends a command nobody listens to any more: `yes | head`. It is how a
/// pipeline works, not something that went wrong.
const NOBODY_LISTENS: i32 = 128 + libc::SIGPIPE;

fn draw(pen: &Pen<'_>, _: Room) -> (State, Text) {
    let facts = pen.facts;
    let names = option(pen, Piece::Result, "signals") == "true";
    let say = |code: &i32| match signal(*code).filter(|_| names) {
        Some(name) => name.to_owned(),
        None => code.to_string(),
    };
    let all = || facts.pipe.iter().map(say).collect::<Vec<_>>().join("|");
    let pipe = option(pen, Piece::Result, "pipe") == "true" && facts.pipe.len() > 1;
    let broke = |code: &i32| *code != 0 && *code != NOBODY_LISTENS;

    let (state, ended) = if let Some(code) = &facts.failed {
        let codes = if pipe { all() } else { say(code) };
        let text = format!("{} {codes}", pen.cross());
        (State::Wrong, pen.text(&text, WRONG))
    } else if pipe && facts.pipe.iter().any(broke) {
        // The last part went well, and it is the one that counts.
        let ink = Ink::new(KIND.tones.attention);
        (State::Attention, pen.text(&all(), ink))
    } else {
        let always = pen.config.of(Piece::Result).and_then(|own| own.show());
        let well = always == Some(Show::Always) && facts.ran.is_some();
        let sign = ["ok", "✓"][usize::from(pen.pictures())];
        (State::Normal, pen.text(if well { sign } else { "" }, QUIET))
    };
    let took = facts.took.filter(|_| !pen.has(Piece::Took));
    let took = took.map(|s| pen.text(&lasted(s), QUIET));
    (state, pen.join([ended].into_iter().chain(took), 2))
}

#[cfg(test)]
mod tests {
    use super::super::dir::tests::alone;
    use super::*;
    use crate::Facts;

    #[test]
    fn each_part_of_a_pipeline() {
        let says = |failed: i32, pipe: &[i32], own: &[&str]| {
            let facts = Facts {
                failed: Some(failed).filter(|c| *c != 0),
                pipe: pipe.to_vec(),
                ran: Some(5),
                ..Facts::default()
            };
            alone(Piece::Result, &facts, own, 80)[1].clone()
        };
        let pipe = ["pipe=true"];
        for (failed, codes, own, text) in [
            (0, &[][..], &[][..], ""),
            (0, &[], &["show=always"], "✓"),
            (1, &[], &pipe, "× 1"),
            (130, &[], &[], "× INT"),
            (130, &[], &["signals=false"], "× 130"),
            // As always, only the last one.
            (1, &[0, 1], &[], "× 1"),
            (0, &[1, 0], &[], ""),
            (1, &[0, 1], &pipe, "× 0|1"),
            (3, &[139, 0, 3], &pipe, "× SEGV|0|3"),
            (0, &[1, 0], &pipe, "1|0"),
            // `yes | head`.
            (0, &[141, 0], &pipe, ""),
            (0, &[141, 0], &["pipe=true", "show=always"], "✓"),
            (0, &[0, 0], &pipe, ""),
        ] {
            assert_eq!(says(failed, codes, own), text, "{failed} {codes:?} {own:?}");
        }
    }
}
