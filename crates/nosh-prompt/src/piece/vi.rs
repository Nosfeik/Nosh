//! The mode of vi, for who edits the line with it. While one writes there is
//! nothing to say, unless it is always wanted.

use super::{Around, Does, Group, Icon, Kind, Opt, Said, State, Takes, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Modo vi", "Vi mode"],
    group: Group::Shell,
    does: Does::Find(find),
    icon: Icon::new("\u{e62b}"),
    tones: Tones::new(Token::Var),
    turn: 65,
    row: Some(65),
    word: ["en", "in"],
    // Not one of the user's: `zsh/lib/prompt.zsh` keeps in it the keymap in
    // force, or nothing while one writes.
    vars: &["_nosh_p_mode"],
    options: &[Opt::new(
        "letter",
        ["Solo la letra", "Only the letter"],
        Takes::Flag,
        "false",
    )],
    sample: "NORMAL",
    ..Kind::NEW
};

/// As vi itself calls them, in every language.
fn find(around: &Around) -> Option<Said> {
    let (name, state) = match around.var("_nosh_p_mode") {
        Some("vicmd") => ("NORMAL", State::Normal),
        Some("visual") => ("VISUAL", State::Normal),
        Some("overwrite") => ("REPLACE", State::Attention),
        _ if around.always() => ("INSERT", State::Normal),
        _ => return None,
    };
    let letter = &name[..1];
    Some(if around.on("letter") {
        Said::new(letter).state(state)
    } else {
        Said::new(name).short(letter).state(state)
    })
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::says;
    use super::*;
    use nosh_config::section::Piece;
    use std::path::Path;

    #[test]
    fn only_when_it_is_not_writing() {
        let look = |vars: &[&str], own: &[&str]| {
            says(Piece::Vi, Path::new("/"), vars, own).map(|s| (s.text, s.state))
        };
        let is = |text: &str, state| Some((text.to_owned(), state));
        assert_eq!(look(&[], &[]), None);
        assert_eq!(look(&[], &["show=always"]), is("INSERT", State::Normal));
        let normal = ["_nosh_p_mode=vicmd"];
        assert_eq!(look(&normal, &[]), is("NORMAL", State::Normal));
        assert_eq!(look(&normal, &["letter=true"]), is("N", State::Normal));
        let over = ["_nosh_p_mode=overwrite"];
        assert_eq!(look(&over, &[]), is("REPLACE", State::Attention));
    }
}
