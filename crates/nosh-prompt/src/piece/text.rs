//! Whatever one wants to have in sight: some words, a variable, or the first
//! line of a file. There are three of them, each with its own place, icon and
//! color:
//!
//! ```toml
//! right = ["result", "text", "text2", "target"]
//!
//! [piece.text]
//! value = "red team"
//!
//! [piece.text2]
//! file = ".client"        # here or in a folder above; or ~/notes/now.txt
//! word = "para"
//! color = "var bold"
//!
//! [piece.text3]
//! var = "CLIENT"
//! ```

use super::{Around, Cost, Does, Group, Icon, Kind, Opt, Said, Takes, Tones};
use nosh_config::Token;
use std::path::PathBuf;

pub const KIND: Kind = slot(["Texto", "Text"]);

const OPTIONS: &[Opt] = &[
    Opt::new("value", ["Texto", "Text"], Takes::Text, ""),
    Opt::new("var", ["Variable", "Variable"], Takes::Text, ""),
    Opt::new("file", ["Archivo", "File"], Takes::Text, ""),
];

/// One of them.
pub(super) const fn slot(title: [&'static str; 2]) -> Kind {
    Kind {
        title,
        group: Group::Shell,
        cost: Cost::File,
        does: Does::Find(find),
        icon: Icon::new(""),
        tones: Tones::new(Token::Soft).fill(Token::Dim),
        turn: 18,
        row: Some(18),
        options: OPTIONS,
        sample: "red team",
        ..Kind::NEW
    }
}

/// More than this is not for a prompt.
const MOST: usize = 40;

fn find(around: &Around) -> Option<Said> {
    let text = match (around.option("value"), around.option("var")) {
        ("", "") => first_line(around, around.option("file"))?,
        // One given to this shell by hand goes first.
        ("", name) => match around.named() {
            Some(value) => value.to_owned(),
            None => variable(name)?,
        },
        (value, _) => value.to_owned(),
    };
    let text = text.trim();
    let said = Said::new(crate::text::middle(text, MOST));
    (!text.is_empty()).then_some(said)
}

/// One of the engagement, `nosh eng set CLIENT=olmeca`. What is not for others
/// to see is not said, whatever the settings want.
fn variable(name: &str) -> Option<String> {
    let secret = ["SECRET", "TOKEN", "PASS", "KEY", "HASH"];
    let upper = name.to_uppercase();
    if secret.iter().any(|s| upper.contains(s)) {
        return None;
    }
    nosh_engage::current().vars.get(name).cloned()
}

fn first_line(around: &Around, file: &str) -> Option<String> {
    if file.is_empty() {
        return None;
    }
    let path = match file.strip_prefix("~/") {
        Some(rest) => around.here.home.join(rest),
        None if file.starts_with('/') => PathBuf::from(file),
        None => around.up(file)?,
    };
    let text = around.read(&path)?;
    text.lines().next().map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::says;
    use super::*;
    use nosh_config::section::Piece;
    use std::path::Path;

    #[test]
    fn some_words() {
        let ask = |own: &[&str]| says(Piece::Text, Path::new("/"), &[], own);
        assert_eq!(ask(&[]), None);
        assert_eq!(ask(&["value=red team"]), Some(Said::new("red team")));
        assert_eq!(ask(&["value= "]), None);
        // Each one has its own.
        let other = says(Piece::Text3, Path::new("/"), &[], &["value=x"]);
        assert_eq!(other, Some(Said::new("x")));
    }

    #[test]
    fn the_first_line_of_a_file() {
        let root = std::env::temp_dir().join(format!("nosh-text-{}", std::process::id()));
        let inner = root.join("scans/full");
        std::fs::create_dir_all(&inner).unwrap();
        std::fs::write(root.join(".client"), "Olmeca, S.A.\nsecond\n").unwrap();
        let whole = format!("file={}", root.join(".client").display());
        for own in ["file=.client", whole.as_str()] {
            let said = says(Piece::Text2, &inner, &[], &[own]);
            assert_eq!(said, Some(Said::new("Olmeca, S.A.")), "{own}");
        }
        assert_eq!(says(Piece::Text2, &inner, &[], &["file=.nobody"]), None);
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_secret_is_not_for_a_prompt() {
        for name in ["PASSWORD", "api_key", "NTHASH"] {
            assert_eq!(variable(name), None);
        }
    }
}
