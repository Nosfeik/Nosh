//! The repositories that are not of git: the branch of Mercurial and its
//! bookmark, and what Jujutsu is working on.
//!
//! Subversion and Fossil keep it in a database of SQLite, and are not here.

use super::around::cloud::{CALM, named};
use super::{Around, Does, Group, Icon, Kind, Said, State, Tones};
use nosh_config::Token;
use nosh_config::section::piece::Side;
use std::path::{Path, PathBuf};

pub const KIND: Kind = Kind {
    title: ["Mercurial y Jujutsu", "Mercurial and Jujutsu"],
    group: Group::Git,
    cost: CALM,
    does: Does::Find(find),
    icon: Icon::new("\u{f126}").plain("⎇", "").needed(),
    tones: Tones::new(Token::Mine).fill(Token::Path),
    side: Side::Left,
    turn: 20,
    row: Some(20),
    word: ["sobre", "on"],
    sample: "hg default",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let found = around.nearest(&[".jj", ".hg"])?;
    if found.parent() == Some(around.home()) {
        return None;
    }
    if found.ends_with(".jj") {
        jujutsu(&found)
    } else {
        mercurial(around, &found)
    }
}

// ---------------------------------------------------------------- Mercurial

fn mercurial(around: &Around, hg: &Path) -> Option<Said> {
    let first = |name: &str| {
        let text = around.read(&hg.join(name))?;
        let line = text.lines().next()?.trim();
        (!line.is_empty()).then(|| line.to_owned())
    };
    let branch = first("branch").unwrap_or_else(|| "default".to_owned());
    let name = first("bookmarks.current").unwrap_or(branch);
    // The first commit it is on: twenty bytes at the start of what it knows of
    // the files, or a name in the second version of it.
    let state = bytes(&hg.join("dirstate"));
    let commit = state.as_deref().and_then(|state| state.get(..20));
    let commit = commit.filter(|id| !id.starts_with(b"dirstate-v2") && id.iter().any(|b| *b != 0));
    let half = [
        "merge/state2",
        "rebasestate",
        "histedit-state",
        "graftstate",
        "bisect.state",
    ];
    let names = ["merge", "rebase", "histedit", "graft", "bisect"];
    let doing = half
        .iter()
        .zip(names)
        .find(|(file, _)| hg.join(file).exists());
    let mut text = format!("hg {name}");
    if let Some(id) = commit {
        text.push_str(&format!(" @{}", &hex(id)[..8]));
    }
    if let Some((_, doing)) = doing {
        text.push_str(&format!(" {doing}"));
    }
    let said = named(&text, &format!("hg {name}"))?;
    Some(match doing {
        Some(_) => said.state(State::Attention),
        None => said,
    })
}

// ---------------------------------------------------------------- Jujutsu

/// The bookmark of the commit it is working on, or the start of its id. All of
/// it is in files of Protocol Buffers with the names of their contents.
fn jujutsu(jj: &Path) -> Option<Said> {
    let checkout = bytes(&jj.join("working_copy/checkout"))?;
    let operation = field(&checkout, 2)?;
    let workspace = field(&checkout, 3)
        .filter(|w| !w.is_empty())
        .unwrap_or(b"default");
    // In a second workspace, `repo` is a file with the path of the first.
    let mut repo = jj.join("repo");
    if repo.is_file() {
        let path = bytes(&repo)?;
        repo = jj.join(PathBuf::from(String::from_utf8(path).ok()?.trim()));
    }
    let store = repo.join("op_store");
    let operation = bytes(&store.join("operations").join(id(operation)?))?;
    let view = bytes(&store.join("views").join(id(field(&operation, 1)?)?))?;
    let commit = fields(&view)
        .filter(|(number, _)| *number == 8)
        .find(|(_, entry)| field(entry, 1) == Some(workspace))
        .and_then(|(_, entry)| field(entry, 2))
        .or_else(|| field(&view, 2))?;
    let start = id(commit)?.get(..8)?.to_owned();
    let mine = fields(&view)
        .filter(|(number, _)| *number == 5)
        .find_map(|(_, bookmark)| {
            // name, and its target: `RefTarget`, whose `commit_id` was a field and
            // is now in a list of terms.
            let holds = |bytes: &[u8]| bytes.windows(commit.len()).any(|part| part == commit);
            let name = field(bookmark, 1)?;
            holds(field(bookmark, 2)?).then(|| String::from_utf8_lossy(name).into_owned())
        });
    match mine {
        Some(name) => named(&format!("jj {name} @{start}"), &format!("jj {name}")),
        None => named(&format!("jj @{start}"), ""),
    }
}

/// The name of a file for an id: nothing that could be a path.
fn id(bytes: &[u8]) -> Option<String> {
    (4..=64).contains(&bytes.len()).then(|| hex(bytes))
}

/// The fields with bytes in them of a message, with their numbers. It ends
/// where something makes no sense.
fn fields(message: &[u8]) -> impl Iterator<Item = (u64, &[u8])> {
    let mut rest = message;
    std::iter::from_fn(move || {
        loop {
            let key = number(&mut rest)?;
            let skip = match key & 7 {
                0 => {
                    number(&mut rest)?;
                    continue;
                }
                1 => 8,
                5 => 4,
                2 => {
                    let length = usize::try_from(number(&mut rest)?).ok()?;
                    let (field, after) = rest.split_at_checked(length)?;
                    rest = after;
                    return Some((key >> 3, field));
                }
                _ => return None,
            };
            rest = rest.get(skip..)?;
        }
    })
}

fn field(message: &[u8], wanted: u64) -> Option<&[u8]> {
    fields(message)
        .find(|(number, _)| *number == wanted)
        .map(|(_, bytes)| bytes)
}

/// A number of seven bits in each byte.
fn number(rest: &mut &[u8]) -> Option<u64> {
    let mut value = 0_u64;
    for turn in 0..10 {
        let (byte, after) = rest.split_first()?;
        *rest = after;
        value |= u64::from(byte & 0x7f) << (7 * turn);
        if byte & 0x80 == 0 {
            return Some(value);
        }
    }
    None
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// The start of a file, without taking it for a text.
fn bytes(path: &Path) -> Option<Vec<u8>> {
    use std::io::Read;
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).ok()?;
    file.take(1 << 20).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::super::around::formats::tests::Dice;
    use super::super::around::tests::Folder;
    use super::*;
    use nosh_config::section::Piece;

    #[test]
    fn mercurial_says_its_branch() {
        let dir = Folder::new("hg");
        dir.write("app/.hg/requires", "store\n");
        dir.write("app/src/x", "");
        let says = || dir.says(Piece::Vcs, "app/src", &[], &[]).unwrap();
        assert_eq!(says().text, "hg default");
        dir.write("app/.hg/branch", "stable\n");
        let mut state = vec![0xab; 20];
        state.extend([0; 40]);
        dir.write("app/.hg/dirstate", state);
        assert_eq!(says().text, "hg stable @abababab");
        dir.write("app/.hg/bookmarks.current", "login");
        dir.write("app/.hg/rebasestate", "");
        let said = says();
        assert_eq!(said.text, "hg login @abababab rebase");
        assert_eq!(said.state, State::Attention);
        dir.write("app/.hg/dirstate", "dirstate-v2\nxxxxxxxxxxxxxxxxxxxxx");
        assert_eq!(says().text, "hg login rebase");
    }

    /// A field of bytes, as Protocol Buffers writes it.
    fn put(number: u8, bytes: &[u8]) -> Vec<u8> {
        let mut out = vec![number << 3 | 2, u8::try_from(bytes.len()).unwrap()];
        out.extend(bytes);
        out
    }

    #[test]
    fn jujutsu_says_what_it_is_on() {
        let dir = Folder::new("jj");
        let (operation, view, commit) = ([1_u8; 64], [2_u8; 64], [0xcd_u8; 20]);
        let checkout = [put(2, &operation), put(3, b"default")].concat();
        dir.write("app/.jj/working_copy/checkout", &checkout);
        let store = "app/.jj/repo/op_store";
        dir.write(
            &format!("{store}/operations/{}", hex(&operation)),
            put(1, &view),
        );
        let on = put(8, &[put(1, b"default"), put(2, &commit)].concat());
        let heads = put(1, &commit);
        let file = format!("{store}/views/{}", hex(&view));
        let write = |all: &[Vec<u8>]| dir.write(&file, all.concat());
        let text = || dir.text(Piece::Vcs, "app", &[]);
        write(&[heads.clone(), on.clone()]);
        assert_eq!(text().as_deref(), Some("jj @cdcdcdcd"));
        let other = put(5, &[put(1, b"main"), put(2, &put(1, &[3; 20]))].concat());
        let mine = put(5, &[put(1, b"login"), put(2, &put(1, &commit))].concat());
        let whole = [heads, other, mine, on];
        write(&whole);
        assert_eq!(text().as_deref(), Some("jj login @cdcdcdcd"));

        // Broken in any way, it is only not said.
        let mut dice = Dice(3);
        let whole = whole.concat();
        for _ in 0..3000 {
            let mut view = whole.clone();
            for _ in 0..=dice.roll(6) {
                let at = dice.roll(view.len());
                view[at] = u8::try_from(dice.roll(256)).unwrap();
            }
            view.truncate(dice.roll(view.len()) + 1);
            assert!(fields(&view).count() <= view.len());
            let _ = fields(&view).filter_map(|(_, f)| field(f, 1)).count();
        }
        dir.write("app/.jj/working_copy/checkout", put(2, b"../../x"));
        assert_eq!(text(), None);
    }
}
