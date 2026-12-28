//! What Timewarrior is counting the time of: the tags of the interval that is
//! open, the last line of the file of the month.

use super::around::cloud::{CALM, named};
use super::{Around, Does, Group, Icon, Kind, Said, Tones};
use nosh_config::Token;
use std::path::PathBuf;

pub const KIND: Kind = Kind {
    title: ["Timewarrior", "Timewarrior"],
    group: Group::Tool,
    cost: CALM,
    does: Does::Find(find),
    icon: Icon::new("\u{f252}")
        .plain("◷", "")
        .called(["tiempo", "time"])
        .needed(),
    tones: Tones::new(Token::String),
    turn: 9,
    row: Some(9),
    word: ["en", "on"],
    vars: &["TIMEWARRIORDB"],
    sample: "olmeca web",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let folders = match around.var("TIMEWARRIORDB") {
        Some(folder) => vec![around.path(folder)],
        None => vec![
            around.home().join(".timewarrior"),
            around.home().join(".local/share/timewarrior"),
        ],
    };
    let months = folders
        .iter()
        .find_map(|f| std::fs::read_dir(f.join("data")).ok())?;
    // `2026-12.data`: the last one by its name.
    let month = |file: &PathBuf| {
        let name = file
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        name.ends_with(".data") && name.starts_with(|c: char| c.is_ascii_digit())
    };
    let last = months.flatten().map(|f| f.path()).filter(month).max()?;
    let tags = open(&around.glance(&last)?)?;
    let tags = if tags.is_empty() {
        "…".to_owned()
    } else {
        tags
    };
    named(&tags, tags.split(' ').next().unwrap_or_default())
}

/// `inc 20261227T180000Z # olmeca "web app"`: without the ` - ` of its end.
fn open(text: &str) -> Option<String> {
    let last = text.lines().rev().find(|line| !line.trim().is_empty())?;
    let rest = last.trim().strip_prefix("inc ")?;
    let (when, tags) = rest.split_once('#').unwrap_or((rest, ""));
    if when.contains(" - ") || when.trim().is_empty() {
        return None;
    }
    // A second `#` is before a note.
    let tags = tags.split(" # ").next().unwrap_or_default();
    Some(tags.replace('"', "").trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use super::*;
    use nosh_config::section::Piece;

    #[test]
    fn what_is_being_done() {
        for (text, tags) in [
            (
                "inc 20261227T160000Z - 20261227T170000Z # x\ninc 20261227T180000Z # olmeca \"web app\"\n",
                Some("olmeca web app"),
            ),
            ("inc 20261227T180000Z # olmeca # a note\n", Some("olmeca")),
            ("inc 20261227T180000Z\n", Some("")),
            ("inc 20261227T160000Z - 20261227T170000Z # x\n", None),
            ("", None),
            ("inc", None),
        ] {
            assert_eq!(open(text).as_deref(), tags, "{text}");
        }
        let dir = Folder::new("timew");
        dir.write(".timewarrior/data/tags.data", "{}");
        dir.write(
            ".timewarrior/data/2026-11.data",
            "inc 20261101T160000Z # old\n",
        );
        dir.write(".timewarrior/data/2026-12.data", "inc 20261227T180000Z\n");
        assert_eq!(dir.text(Piece::Timew, ".", &[]).as_deref(), Some("…"));
    }
}
