//! How long the last command took. Without this piece, the result says it.

use super::{Around, Does, Group, Icon, Kind, Opt, Said, Takes, Tones};
use crate::facts::lasted;
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Duración", "Duration"],
    group: Group::Shell,
    does: Does::Find(find),
    icon: Icon::new("\u{f252}").plain("⧗", ""),
    tones: Tones::new(Token::Dim),
    turn: 45,
    row: Some(45),
    word: ["tardó", "took"],
    options: &[
        // Without it, the `slow` of the whole prompt.
        Opt::new("from", ["Desde (s)", "From (s)"], Takes::Number(3600), "10"),
        Opt::new("decimals", ["Decimales", "Decimals"], Takes::Number(3), "0"),
        Opt::new(
            "format",
            ["Formato", "Format"],
            Takes::Names(&["units", "clock"]),
            "units",
        ),
    ],
    sample: "4m 12s",
    ..Kind::NEW
};

/// From `from` seconds on, or every time with `show = "always"`.
fn find(around: &Around) -> Option<Said> {
    let ran = around.here.ran?;
    let from = match around.own.get("from") {
        Some(_) => u64::from(around.number("from")) * 1000,
        None => (u64::from(around.here.slow) * 1000).max(1000),
    };
    if !around.always() && ran < from {
        return None;
    }
    let decimals = around.number("decimals") as usize;
    let clock = around.option("format") == "clock";
    Some(Said::new(match ran {
        // Under a minute there is room for more.
        0..60_000 if decimals > 0 => format!("{:.decimals$}s", ran as f64 / 1000.0),
        0..1000 => format!("{ran}ms"),
        60_000.. if clock => watch(ran / 1000),
        _ => lasted(ran / 1000),
    }))
}

/// `4:12`, `1:03:07`.
fn watch(seconds: u64) -> String {
    let (hours, minutes, rest) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes}:{rest:02}"),
        _ => format!("{hours}:{minutes:02}:{rest:02}"),
    }
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::says_after;
    use nosh_config::section::Piece;
    use std::path::Path;

    #[test]
    fn only_what_is_worth_saying() {
        let says = |ran, own: &[&str]| {
            let said = says_after(Piece::Took, Path::new("/"), &[], own, ran);
            said.map(|s| s.text)
        };
        assert_eq!(says(None, &["show=always"]), None);
        assert_eq!(says(Some(9_999), &[]), None);
        assert_eq!(says(Some(252_300), &[]).as_deref(), Some("4m 12s"));
        assert_eq!(
            says(Some(12_345), &["decimals=2"]).as_deref(),
            Some("12.35s")
        );
        assert_eq!(says(Some(340), &["show=always"]).as_deref(), Some("340ms"));
        let both = ["show=always", "decimals=1"];
        assert_eq!(says(Some(340), &both).as_deref(), Some("0.3s"));
        assert_eq!(says(Some(3_100), &["from=3"]).as_deref(), Some("3s"));
        assert_eq!(says(Some(2_900), &["from=3"]), None);
        assert_eq!(says(Some(20), &["from=0"]).as_deref(), Some("20ms"));
        let clock = |ran| says(Some(ran), &["format=clock"]);
        assert_eq!(clock(252_300).as_deref(), Some("4:12"));
        assert_eq!(clock(3_787_000).as_deref(), Some("1:03:07"));
        assert_eq!(clock(42_000).as_deref(), Some("42s"));
    }
}
