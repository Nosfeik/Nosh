//! What is left in a `todo.txt`: the lines that are not done.

use super::around::cloud::CALM;
use super::{Around, Does, Group, Icon, Kind, Said, Tones};
use nosh_config::Token;
use std::path::PathBuf;

pub const KIND: Kind = Kind {
    title: ["todo.txt", "todo.txt"],
    group: Group::Tool,
    cost: CALM,
    does: Does::Find(find),
    icon: Icon::new("\u{f0ae}").plain("☰", "todo").needed(),
    tones: Tones::new(Token::String),
    turn: 8,
    row: Some(8),
    word: ["quedan", "left"],
    vars: &["TODO_FILE", "TODO_DIR", "TODOTXT_CFG_FILE"],
    sample: "7",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let text = around.glance(&file(around)?)?;
    let left = text.lines().filter(|line| {
        let line = line.trim();
        !line.is_empty() && !line.starts_with("x ")
    });
    let count = left.count();
    (count > 0 || around.always()).then(|| Said::new(count.to_string()))
}

/// What the variables say, or the settings of `todo.sh`: a script, of which
/// only `TODO_DIR=...` and `TODO_FILE=...` are understood.
fn file(around: &Around) -> Option<PathBuf> {
    let from = |folder: PathBuf| folder.join("todo.txt");
    if let Some(file) = around.var("TODO_FILE") {
        return Some(around.path(file));
    }
    if let Some(folder) = around.var("TODO_DIR") {
        return Some(from(around.path(folder)));
    }
    let usual = [
        ".todo/config",
        "todo.cfg",
        ".todo.cfg",
        ".config/todo/config",
    ];
    let mut files: Vec<PathBuf> = usual.iter().map(|f| around.home().join(f)).collect();
    if let Some(own) = around.var("TODOTXT_CFG_FILE") {
        files.insert(0, around.path(own));
    }
    let text = files.iter().find_map(|file| around.read(file))?;
    let of = |name: &str| {
        text.lines().find_map(|line| {
            let line = line.trim();
            let line = line.strip_prefix("export ").unwrap_or(line).trim_start();
            let value = line.strip_prefix(name)?.strip_prefix('=')?;
            Some(
                value
                    .split(" #")
                    .next()?
                    .trim()
                    .trim_matches(['"', '\''])
                    .to_owned(),
            )
        })
    };
    let folder = of("TODO_DIR").map(|folder| around.path(&folder));
    match (of("TODO_FILE"), folder) {
        (Some(file), Some(folder)) => match file.strip_prefix("$TODO_DIR/") {
            Some(name) => Some(folder.join(name)),
            None => Some(around.path(&file)),
        },
        (Some(file), None) => Some(around.path(&file)),
        (None, Some(folder)) => Some(from(folder)),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn the_ones_that_are_left() {
        let dir = Folder::new("todo");
        let text = |vars: &[&str]| dir.text(Piece::Todo, ".", vars);
        assert_eq!(text(&[]), None);
        dir.write(
            "notes/todo.txt",
            "(A) report +olmeca\nx 2026-12-01 scan\n\nxfreerdp notes\n",
        );
        assert_eq!(text(&["TODO_DIR=@/notes"]).as_deref(), Some("2"));
        assert_eq!(text(&["TODO_FILE=~/notes/todo.txt"]).as_deref(), Some("2"));
        dir.write(
            ".todo/config",
            "export TODO_DIR=\"$HOME/notes\"\nexport TODO_FILE=\"$TODO_DIR/todo.txt\"\n",
        );
        assert_eq!(text(&[]).as_deref(), Some("2"));
        dir.write("notes/todo.txt", "x done\n");
        assert_eq!(text(&[]), None);
        // Something that would run in a script is only a strange name.
        dir.write(".todo/config", "TODO_DIR=$(touch ran)\n");
        assert_eq!(text(&[]), None);
    }
}
