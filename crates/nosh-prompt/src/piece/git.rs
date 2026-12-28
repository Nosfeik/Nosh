//! The branch, and what is different from the last commit.

use super::{Does, Group, Icon, Kind, Opt, State, Takes, Tones};
use crate::draw::{Pen, Room, Spot};
use crate::facts::{Changes, Git, Head};
use crate::text::{Ink, Text, middle};
use nosh_config::Token;
use nosh_config::section::Piece;
use nosh_config::section::piece::Side;

pub const KIND: Kind = Kind {
    title: ["Rama de git", "Git branch"],
    group: Group::Git,
    does: Does::Draw(draw),
    icon: Icon::new("\u{f126}").plain("⎇", "").needed(),
    tones: Tones::new(Token::Mine)
        .fill(Token::Path)
        .attention(Token::Var),
    side: Side::Left,
    turn: 20,
    row: Some(20),
    word: ["sobre", "on"],
    options: &[Opt::new(
        "detail",
        ["Detalle", "Detail"],
        Takes::Names(&["short", "full", "words"]),
        "short",
    )],
    ..Kind::NEW
};

/// The longest branch before the command.
const LONG: usize = 32;
/// The longest tag, or name of a working folder.
const TAG: usize = 20;

/// How much is said.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Detail {
    /// The branch, its distance and its files.
    Short,
    /// Also the tag, the stashes, where it is pushed, the step of a rebase.
    Full,
    /// All of it in words.
    Words,
}

fn draw(pen: &Pen<'_>, room: Room) -> (State, Text) {
    let most = match room.spot {
        Spot::Before(_) => LONG,
        Spot::Beside => 24,
        Spot::Row if pen.narrow() => 14,
        Spot::Row => 24,
    };
    let Some(git) = &pen.facts.git else {
        return (State::Normal, Text::default());
    };
    let said = pen.config.of(Piece::Git).and_then(|own| own.get("detail"));
    let detail = match said {
        Some("full") if !room.short => Detail::Full,
        Some("words") if !room.short => Detail::Words,
        _ => Detail::Short,
    };
    let mut line = one(pen, git, most, detail);
    // Before the command, what does not shrink goes: better with signs than
    // with words, and better the usual than nothing.
    if let Spot::Before(_) = room.spot {
        for less in [Detail::Full, Detail::Short] {
            if detail != Detail::Short && line.width() > pen.canvas.columns * 2 / 5 {
                line = one(pen, git, most, less);
            }
        }
    }
    (state(&git.changes), line)
}

fn one(pen: &Pen<'_>, git: &Git, most: usize, detail: Detail) -> Text {
    let Git {
        head,
        changes,
        stale,
    } = git;
    let ink = |color| Ink::new(if *stale { Token::Short } else { color });
    let mut line = pen.icon(Piece::Git, KIND.icon, ink(Token::Mine));
    let name = match head {
        // Twelve and twelve.
        Head::Branch(name) if most == LONG && name.chars().count() > most => middle(name, 25),
        Head::Branch(name) if name.chars().count() > most => middle(name, (most - 1) / 2 * 2 + 1),
        Head::Branch(name) => name.clone(),
        Head::Commit(id) => format!("@{id}"),
    };
    line.add(pen.text(&name, ink(Token::Mine)));
    if detail == Detail::Words {
        for (text, color) in words(changes, pen.canvas.english) {
            line.add(pen.text(", ", ink(Token::Dim)));
            line.add(pen.text(&text, ink(color)));
        }
        return line;
    }
    let mut say = |text: &str, color| line.add(pen.text(&format!(" {text}"), ink(color)));
    let more = &changes.more;
    let sign = |picture, letter| if pen.pictures() { picture } else { letter };
    if detail == Detail::Full {
        if more.bare {
            say("bare", Token::Mine);
        }
        if let Some(name) = &more.worktree {
            // Nearly everybody names the folder after the branch.
            let same = matches!(head, Head::Branch(branch) if branch == name);
            let name = if same { "worktree" } else { name };
            say(&format!("({})", middle(name, TAG)), Token::Mine);
        }
        if let Some(tag) = &more.tag {
            say(&format!("#{}", middle(tag, TAG)), Token::Mine);
        }
    }
    let count = |say: &mut dyn FnMut(&str, Token), sign: &str, count: usize, color| {
        if count > 0 {
            say(&format!("{sign}{count}"), color);
        }
    };
    count(&mut say, "↓", changes.behind, Token::Mine);
    count(&mut say, "↑", changes.ahead, Token::Mine);
    if detail == Detail::Full {
        count(&mut say, sign("«", "<"), more.push_behind, Token::Mine);
        count(&mut say, sign("»", ">"), more.push_ahead, Token::Mine);
    }
    if let Some(action) = changes.action {
        say(action, Token::Change);
        if let Some((now, all)) = more.step.filter(|_| detail == Detail::Full) {
            say(&format!("{now}/{all}"), Token::Change);
        }
    }
    count(&mut say, "~", changes.conflicts, Token::Change);
    count(&mut say, "+", changes.staged, Token::Change);
    count(&mut say, "!", changes.changed, Token::Change);
    count(&mut say, "?", changes.untracked, Token::Change);
    if more.partial {
        say("…", Token::Change);
    }
    if detail == Detail::Full {
        count(&mut say, sign("◫", "sub"), more.submodules, Token::Change);
        count(&mut say, sign("≡", "s"), more.stashes, Token::Mine);
    }
    line
}

/// What there is, one thing after another, as one would say it.
fn words(changes: &Changes, english: bool) -> Vec<(String, Token)> {
    let more = &changes.more;
    let tongue = usize::from(english);
    let name = |words: [&str; 2], name: &Option<String>| {
        let name = name.as_ref()?;
        Some(format!("{} {}", words[tongue], middle(name, TAG)))
    };
    // How many, for one and for more of them, in the two languages.
    let count = |count: usize, one: [&str; 2], many: [&str; 2]| {
        let words = if count == 1 { one } else { many };
        (count > 0).then(|| format!("{count} {}", words[tongue]))
    };
    let same = |number: usize, words: [&str; 2]| count(number, words, words);
    let action = changes.action.map(|action| match more.step {
        Some((now, all)) => format!("{action} {now} {} {all}", ["de", "of"][tongue]),
        None => action.to_owned(),
    });
    let (mine, change) = (Token::Mine, Token::Change);
    let all = [
        (
            more.bare
                .then(|| ["sin archivos", "bare"][tongue].to_owned()),
            mine,
        ),
        (name(["carpeta", "worktree"], &more.worktree), mine),
        (name(["etiqueta", "tag"], &more.tag), mine),
        (same(changes.behind, ["por bajar", "behind"]), mine),
        (same(changes.ahead, ["por subir", "ahead"]), mine),
        (
            same(more.push_behind, ["por bajar del tuyo", "behind yours"]),
            mine,
        ),
        (
            same(more.push_ahead, ["por subir al tuyo", "ahead of yours"]),
            mine,
        ),
        (action, change),
        (
            count(
                changes.conflicts,
                ["conflicto", "conflict"],
                ["conflictos", "conflicts"],
            ),
            change,
        ),
        (
            count(changes.staged, ["listo", "staged"], ["listos", "staged"]),
            change,
        ),
        (
            count(
                changes.changed,
                ["cambiado", "changed"],
                ["cambiados", "changed"],
            ),
            change,
        ),
        (
            count(changes.untracked, ["nuevo", "new"], ["nuevos", "new"]),
            change,
        ),
        (
            more.partial
                .then(|| ["y quizá más", "maybe more"][tongue].to_owned()),
            change,
        ),
        (
            count(
                more.submodules,
                ["submódulo", "submodule"],
                ["submódulos", "submodules"],
            ),
            change,
        ),
        (
            count(
                more.stashes,
                ["guardado", "stash"],
                ["guardados", "stashes"],
            ),
            mine,
        ),
    ];
    all.into_iter()
        .filter_map(|(text, color)| Some((text?, color)))
        .collect()
}

fn state(changes: &Changes) -> State {
    let pending = changes.staged + changes.changed + changes.untracked + changes.conflicts;
    if pending > 0 || changes.action.is_some() {
        State::Attention
    } else {
        State::Normal
    }
}

#[cfg(test)]
mod tests;
