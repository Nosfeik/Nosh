//! The architecture the shell sees, which is not always the one of the
//! processor: `setarch`, or a container of another one.

use super::{Around, Does, Group, Icon, Kind, Said, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Arquitectura", "Architecture"],
    group: Group::System,
    does: Does::Find(find),
    icon: Icon::new("\u{f2db}"),
    tones: Tones::new(Token::Dim),
    turn: 7,
    row: Some(7),
    word: ["en", "on"],
    vars: &["CPUTYPE"],
    sample: "x86_64",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let own = around.var("CPUTYPE").unwrap_or(std::env::consts::ARCH);
    Some(Said::new(own))
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::says;
    use nosh_config::section::Piece;
    use std::path::Path;

    #[test]
    fn the_one_of_the_shell() {
        let said = |vars: &[&str]| says(Piece::Arch, Path::new("/"), vars, &[]).unwrap().text;
        assert_eq!(said(&["CPUTYPE=aarch64"]), "aarch64");
        assert_eq!(said(&[]), std::env::consts::ARCH);
    }
}
