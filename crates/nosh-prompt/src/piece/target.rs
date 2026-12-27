//! What is being attacked now, and the engagement when this is not its folder.

use super::{Does, Group, Icon, Kind, State, Tones};
use crate::draw::{Pen, QUIET, Room, THEIRS};
use crate::text::Text;
use nosh_config::Token;
use nosh_config::section::Piece;

pub const KIND: Kind = Kind {
    title: ["Target", "Target"],
    group: Group::Work,
    does: Does::Draw(draw),
    icon: Icon::new("\u{f04fe}").before("\u{f9fd}").plain("◎", ""),
    tones: Tones::new(Token::Accent),
    turn: 80,
    row: None,
    stays: 80,
    word: ["contra", "against"],
    ..Kind::NEW
};

fn draw(pen: &Pen<'_>, _: Room) -> (State, Text) {
    // Its own piece says it better.
    let told = pen.has(Piece::Engagement);
    let outside = pen.facts.outside.as_deref().filter(|_| !told);
    let outside = outside.map_or_else(Text::default, |name| pen.text(name, QUIET));
    let Some(target) = pen.facts.target.as_deref() else {
        return (State::Normal, outside);
    };
    let mut line = pen.icon(Piece::Target, KIND.icon, THEIRS);
    line.add(pen.theirs(target));
    (State::Theirs, pen.join([outside, line], 2))
}
