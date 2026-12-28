//! Whether the history is that of this folder or the one of everywhere, for
//! who has the plugin `per-directory-history`.

use super::{Around, Does, Group, Icon, Kind, Said, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Historial", "History"],
    group: Group::Shell,
    does: Does::Find(find),
    icon: Icon::new("\u{f1da}")
        .called(["historial", "history"])
        .needed(),
    tones: Tones::new(Token::Dim),
    turn: 8,
    row: Some(8),
    vars: &["_per_directory_history_is_global"],
    sample: "local",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    Some(Said::new(
        match around.var("_per_directory_history_is_global")? {
            "true" => "global",
            _ => "local",
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::says;
    use nosh_config::section::Piece;
    use std::path::Path;

    #[test]
    fn the_one_in_use() {
        for (vars, text) in [
            (&[][..], None),
            (&["_per_directory_history_is_global=true"], Some("global")),
            (&["_per_directory_history_is_global=false"], Some("local")),
        ] {
            let said = says(Piece::History, Path::new("/"), vars, &[]);
            assert_eq!(said.map(|s| s.text).as_deref(), text);
        }
    }
}
