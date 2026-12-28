//! The pending tasks of Taskwarrior 2, and in the color of what is wrong if
//! some is late. Taskwarrior 3 has them in a database that nobody but it can
//! count: there, nothing is said.

use super::around::cloud::{CALM, folder};
use super::{Around, Does, Group, Icon, Kind, Said, State, Tones};
use nosh_config::Token;
use std::time::SystemTime;

pub const KIND: Kind = Kind {
    title: ["Taskwarrior", "Taskwarrior"],
    group: Group::Tool,
    cost: CALM,
    does: Does::Find(find),
    icon: Icon::new("\u{f046}")
        .plain("☑", "")
        .called(["tareas", "tasks"])
        .needed(),
    tones: Tones::new(Token::String),
    turn: 8,
    row: Some(8),
    word: ["quedan", "left"],
    vars: &["TASKDATA", "TASKRC"],
    sample: "4",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let data = match around.var("TASKDATA") {
        Some(data) => around.path(data),
        None => {
            let rc = around
                .glance(&folder(around, "TASKRC", ".taskrc"))
                .unwrap_or_default();
            let mut lines = rc.lines();
            let said = lines.find_map(|line| line.trim().strip_prefix("data.location="));
            around.path(said.unwrap_or("~/.task"))
        }
    };
    if data.join("taskchampion.sqlite3").exists() {
        return None;
    }
    let now = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .ok()?;
    let (pending, late) = count(&around.glance(&data.join("pending.data"))?, now.as_secs());
    if pending == 0 && !around.always() {
        return None;
    }
    let state = if late > 0 {
        State::Attention
    } else {
        State::Normal
    };
    let text = match late {
        0 => pending.to_string(),
        late => format!("{pending} !{late}"),
    };
    Some(Said::new(text).state(state))
}

/// How many there are, and how many of them should be done by `now`. A line
/// for each: `[description:"x" due:"1735689600" status:"pending"]`.
fn count(text: &str, now: u64) -> (usize, usize) {
    let pending = text
        .lines()
        .filter(|line| line.contains("status:\"pending\""));
    pending.fold((0, 0), |(all, late), line| {
        let due = line
            .split(" due:\"")
            .nth(1)
            .or_else(|| line.split("[due:\"").nth(1));
        let due = due.and_then(|rest| rest.split('"').next()?.parse::<u64>().ok());
        (
            all + 1,
            late + usize::from(due.is_some_and(|due| due < now)),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use super::*;
    use nosh_config::section::Piece;

    #[test]
    fn the_pending_ones_and_the_late_ones() {
        let text = "[description:\"report\" due:\"100\" status:\"pending\"]\n[description:\"scan\" status:\"pending\"]\n[description:\"x\" status:\"completed\"]\n[due:\"900\" status:\"pending\"]\n";
        assert_eq!(count(text, 500), (3, 1));
        let dir = Folder::new("task");
        assert_eq!(dir.text(Piece::Task, ".", &[]), None);
        dir.write(".taskrc", "# x\ndata.location=~/notes/task\n");
        dir.write(
            "notes/task/pending.data",
            "[description:\"scan\" status:\"pending\"]\n",
        );
        assert_eq!(dir.text(Piece::Task, ".", &[]).as_deref(), Some("1"));
        dir.write("notes/task/pending.data", text);
        let said = dir.says(Piece::Task, ".", &[], &[]).unwrap();
        assert_eq!((said.text.as_str(), said.state), ("3 !2", State::Attention));
        dir.write("notes/task/taskchampion.sqlite3", "");
        assert_eq!(dir.text(Piece::Task, ".", &[]), None);
    }
}
