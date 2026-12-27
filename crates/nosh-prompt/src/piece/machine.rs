//! Which machine this is, when it is not the usual one: a container, another
//! one over SSH, this one as root or as another user than the one who logged
//! in. With `show = "always"`, who and where also when it is the usual one.

use super::dir::option;
use super::{Does, Group, Icon, Kind, Opt, State, Takes, Tones};
use crate::draw::{MINE, Pen, QUIET, Room};
use crate::facts::me;
use crate::text::{Ink, Text};
use nosh_config::Token;
use nosh_config::section::Piece;
use nosh_config::section::piece::{Show, Side};
use nosh_config::section::shape::{Rows, Sign};

pub const KIND: Kind = Kind {
    title: ["Máquina", "Machine"],
    group: Group::Shell,
    does: Does::Draw(draw),
    icon: Icon::new("\u{f1b2}"),
    tones: Tones::new(Token::Dim).fill(Token::Soft),
    side: Side::Left,
    turn: 60,
    row: None,
    word: ["en", "in"],
    options: &[Opt::new(
        "says",
        ["Dice", "Says"],
        Takes::Names(&["both", "user", "host"]),
        "both",
    )],
    sample: "kali",
    ..Kind::NEW
};

fn draw(pen: &Pen<'_>, _: Room) -> (State, Text) {
    let facts = pen.facts;
    if facts.remote.is_some() {
        // In one line it goes before everything, also without this piece.
        let there = pen.shape.rows != Rows::One;
        let text = if there { pen.remote() } else { Text::default() };
        return (State::Theirs, text);
    }
    if let Some(name) = &facts.container {
        let ink = if pen.one_sentence() { MINE } else { QUIET };
        let mut line = pen.icon(Piece::Machine, KIND.icon, ink);
        line.add(pen.text(name, ink));
        return (State::Normal, line);
    }
    let strong = Ink::new(Token::Text).bold();
    let own = pen.config.of(Piece::Machine).and_then(|own| own.show());
    let text = if own == Some(Show::Always) {
        let user = if facts.root { "root" } else { &me().user };
        let ink = if facts.root || me().other {
            strong
        } else {
            QUIET
        };
        let host = &me().host;
        let text = match option(pen, Piece::Machine, "says") {
            "user" => user.to_owned(),
            "host" => host.clone(),
            _ => format!("{user}@{host}"),
        };
        pen.text(&text, ink)
    } else if facts.root {
        // `#` before the command says the same.
        if pen.shape.sign == Sign::None {
            pen.text("root", strong)
        } else {
            Text::default()
        }
    } else if me().other {
        pen.text(&me().user, strong)
    } else {
        Text::default()
    };
    (State::Normal, text)
}

#[cfg(test)]
mod tests {
    use super::super::dir::tests::alone;
    use super::*;
    use crate::Facts;

    #[test]
    fn who_and_where_when_it_matters_or_always() {
        let says = |facts: &Facts, own: &[&str]| {
            let [left, _] = alone(Piece::Machine, facts, own, 120);
            left.contains(&me().host).then_some(left)
        };
        let here = Facts::default();
        // Whoever runs the tests is who logged in, or nobody knows.
        assert_eq!(says(&here, &[]), None);
        let me = format!("{}@{}", me().user, me().host);
        assert!(says(&here, &["show=always"]).unwrap().contains(&me));
        let host = says(&here, &["show=always", "says=host"]).unwrap();
        assert!(!host.contains('@'), "{host}");
        let root = Facts {
            root: true,
            ..Facts::default()
        };
        let root = says(&root, &["show=always"]).unwrap();
        assert!(root.contains("root@"), "{root}");
        // A container has a name of its own, always said.
        let boxed = Facts {
            container: Some("hacking".to_owned()),
            ..Facts::default()
        };
        let [boxed, _] = alone(Piece::Machine, &boxed, &["show=always"], 120);
        assert!(boxed.contains("hacking"), "{boxed}");
    }
}
