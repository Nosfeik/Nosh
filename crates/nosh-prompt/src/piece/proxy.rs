//! The proxy the programs of this shell go through: its host and its port,
//! without the user and the password it can have.

use super::{Around, Does, Group, Icon, Kind, Said, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Proxy", "Proxy"],
    group: Group::System,
    does: Does::Find(find),
    icon: Icon::new("\u{f21b}").plain("proxy", "proxy").needed(),
    tones: Tones::new(Token::Option),
    turn: 28,
    row: Some(28),
    word: ["por", "through"],
    vars: ORDER,
    sample: "127.0.0.1:8080",
    ..Kind::NEW
};

/// The first one is said. curl wants the first three in small letters.
const ORDER: &[&str] = &[
    "https_proxy",
    "http_proxy",
    "all_proxy",
    "HTTPS_PROXY",
    "HTTP_PROXY",
    "ALL_PROXY",
];

fn find(around: &Around) -> Option<Said> {
    let value = ORDER.iter().find_map(|name| around.var(name))?;
    // It can come without `http://`, and then a user is as if it was a host.
    let rest = value.split_once("://").map_or(value, |(_, rest)| rest);
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let host = host.rsplit('@').next().unwrap_or_default();
    crate::facts::target(host).map(Said::new)
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::says;
    use nosh_config::section::Piece;
    use std::path::Path;

    #[test]
    fn where_it_goes_and_not_with_what() {
        for (vars, text) in [
            (&[][..], None),
            (
                &["http_proxy=http://127.0.0.1:8080"],
                Some("127.0.0.1:8080"),
            ),
            (&["HTTP_PROXY=http://10.0.0.1:3128/"], Some("10.0.0.1:3128")),
            (
                &["all_proxy=socks5h://localhost:1080"],
                Some("localhost:1080"),
            ),
            (
                &["https_proxy=http://ana:Otono2026@proxy.lan:3128"],
                Some("proxy.lan:3128"),
            ),
            (
                &["http_proxy=ana:Otono2026@proxy.lan:3128"],
                Some("proxy.lan:3128"),
            ),
            (&["http_proxy="], None),
        ] {
            let said = says(Piece::Proxy, Path::new("/"), vars, &[]);
            assert_eq!(said.map(|s| s.text).as_deref(), text, "{vars:?}");
        }
    }
}
