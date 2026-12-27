//! What is drawn, and what is read of repositories made by the real git.

use super::super::around::formats::tests::Dice;
use super::super::around::tests::Folder;
use super::*;
use crate::facts::Facts;
use crate::git::{More, find, head, limited, look};
use nosh_config::{Config, Depth, Mode, Theme};
use nosh_core::disk::Disk;
use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

fn drawn(detail: &str, changes: Changes, columns: usize, english: bool, rich: bool) -> String {
    let mut config = Config::default();
    config.prompt.pieces = vec![Piece::Git];
    let own = config.prompt.own.entry(Piece::Git).or_default();
    own.set("detail", Some(detail));
    let facts = Facts {
        git: Some(Git {
            head: Head::Branch("main".to_owned()),
            changes,
            stale: false,
        }),
        ..Facts::default()
    };
    let canvas = crate::Canvas {
        columns,
        english,
        pictures: rich,
        ..crate::Canvas::default()
    };
    let theme = Theme::new(&config, Mode::Dark, Depth::True);
    let line = crate::draw(&facts, &config, &theme, &canvas).left.plain();
    let start = line.find("main").unwrap();
    line[start..].trim_end_matches(['❯', '>', ' ']).to_owned()
}

#[test]
fn as_much_as_one_wants() {
    let all = Changes {
        behind: 2,
        ahead: 1,
        action: Some("rebase"),
        conflicts: 1,
        staged: 2,
        changed: 3,
        untracked: 4,
        more: More {
            stashes: 2,
            tag: Some("v1.2".to_owned()),
            step: Some((3, 7)),
            push_behind: 1,
            push_ahead: 5,
            submodules: 1,
            bare: false,
            worktree: Some("fix".to_owned()),
            partial: true,
        },
    };
    let short = "main ↓2 ↑1 rebase ~1 +2 !3 ?4 …";
    assert_eq!(drawn("short", all.clone(), 300, false, true), short);
    let full = "main (fix) #v1.2 ↓2 ↑1 «1 »5 rebase 3/7 ~1 +2 !3 ?4 … ◫1 ≡2";
    assert_eq!(drawn("full", all.clone(), 300, false, true), full);
    let plain = "main (fix) #v1.2 ↓2 ↑1 <1 >5 rebase 3/7 ~1 +2 !3 ?4 … sub1 s2";
    assert_eq!(drawn("full", all.clone(), 300, false, false), plain);
    // Where it does not fit, less is said.
    assert_eq!(drawn("words", all.clone(), 190, false, true), full);
    assert_eq!(drawn("words", all.clone(), 110, false, true), short);
    assert_eq!(
        drawn("words", all, 600, false, true),
        "main, carpeta fix, etiqueta v1.2, 2 por bajar, 1 por subir, 1 por bajar del tuyo, \
         5 por subir al tuyo, rebase 3 de 7, 1 conflicto, 2 listos, 3 cambiados, 4 nuevos, \
         y quizá más, 1 submódulo, 2 guardados"
    );
    let bare = Changes {
        more: More {
            bare: true,
            stashes: 1,
            ..More::default()
        },
        ..Changes::default()
    };
    assert_eq!(drawn("short", bare.clone(), 200, false, true), "main");
    assert_eq!(drawn("words", bare, 200, true, true), "main, bare, 1 stash");
}

/// The real git, to make what is then read without it.
fn git(folder: &Path, args: &str) {
    let done = Command::new("git")
        .args(["-c", "user.name=lab", "-c", "user.email=lab@lab"])
        .args(["-c", "protocol.file.allow=always"])
        .args(args.split(' '))
        .current_dir(folder)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env("GIT_EDITOR", "true")
        .output()
        .unwrap();
    // The ones that stop half way end badly.
    let half = ["rebase", "merge", "cherry-pick"].contains(&args.split(' ').next().unwrap());
    assert!(half || done.status.success(), "{args}: {done:?}");
}

fn seen(folder: &Path) -> (Head, Changes) {
    let place = find(folder, Path::new("/"), &Disk::default()).unwrap();
    let changes = look(&place, &Arc::new(AtomicBool::new(false))).unwrap();
    (head(&place).unwrap(), changes)
}

#[test]
fn all_there_is_in_a_repository() {
    let dir = Folder::new("git");
    let app = dir.at("app");
    std::fs::create_dir(&app).unwrap();
    git(&app, "init -q -b main");
    dir.write("app/a", "1\n");
    git(&app, "add -A");
    git(&app, "commit -qm one");
    git(&app, "tag v1.9");
    git(&app, "tag -a v1.10 -m x");
    let (_, changes) = seen(&app);
    assert_eq!(changes.more.tag.as_deref(), Some("v1.10"));
    assert_eq!(
        changes.more,
        More {
            tag: changes.more.tag.clone(),
            ..More::default()
        }
    );

    // It follows one place and is pushed to another.
    git(&dir.at("."), "clone -q --bare app theirs");
    git(&dir.at("."), "clone -q --bare app mine");
    git(&app, "remote add origin ../theirs");
    git(&app, "remote add fork ../mine");
    git(&app, "fetch -q --all");
    git(&app, "branch -q -u origin/main");
    dir.write("app/a", "2\n");
    git(&app, "commit -qam two");
    git(&app, "push -q fork main");
    dir.write("app/a", "3\n");
    git(&app, "commit -qam three");
    let (_, changes) = seen(&app);
    assert_eq!((changes.ahead, changes.more.push_ahead), (2, 0));
    git(&app, "config remote.pushDefault fork");
    let (_, changes) = seen(&app);
    assert_eq!((changes.ahead, changes.behind), (2, 0));
    assert_eq!((changes.more.push_ahead, changes.more.push_behind), (1, 0));
    assert_eq!(changes.more.tag, None);

    for text in ["4", "5"] {
        dir.write("app/a", text);
        git(&app, "stash -q");
    }
    git(&app, "worktree add -q ../other -b other");
    let (head_, changes) = seen(&dir.at("other"));
    assert_eq!(head_, Head::Branch("other".to_owned()));
    assert_eq!(changes.more.worktree.as_deref(), Some("other"));
    assert_eq!(changes.more.stashes, 2);
    let (_, changes) = seen(&app);
    assert_eq!((changes.more.stashes, &changes.more.worktree), (2, &None));

    // A rebase that stops in the second of three.
    git(&app, "checkout -q -b late HEAD~2");
    for (file, text) in [("b", "1"), ("a", "9"), ("c", "1")] {
        dir.write(&format!("app/{file}"), text);
        git(&app, "add -A");
        git(&app, "commit -qm x");
    }
    git(&app, "rebase main");
    let (head_, changes) = seen(&app);
    assert_eq!(head_, Head::Branch("late".to_owned()));
    assert_eq!(
        (changes.action, changes.more.step),
        (Some("rebase"), Some((2, 3)))
    );
    assert_eq!(changes.conflicts, 1);
    git(&app, "rebase --abort");

    // Without files of its own, also from inside.
    let (head_, changes) = seen(&dir.at("mine/refs"));
    assert_eq!(head_, Head::Branch("main".to_owned()));
    assert!(changes.more.bare);
    let inside = find(&app.join(".git/refs"), Path::new("/"), &Disk::default());
    assert_eq!(inside.unwrap().work, app);
}

#[test]
fn a_submodule_at_another_commit() {
    let dir = Folder::new("submodule");
    for name in ["lib", "app"] {
        std::fs::create_dir(dir.at(name)).unwrap();
        git(&dir.at(name), "init -q -b main");
        git(&dir.at(name), "commit -q --allow-empty -m x");
    }
    let app = dir.at("app");
    git(&app, "submodule --quiet add ../lib lib");
    git(&app, "commit -qm lib");
    assert_eq!(seen(&app).1, Changes::default());
    git(&dir.at("app/lib"), "commit -q --allow-empty -m y");
    let (_, changes) = seen(&app);
    assert_eq!((changes.changed, changes.more.submodules), (1, 1));
}

#[test]
fn what_was_counted_when_time_ran_out() {
    let dir = Folder::new("partial");
    let app = dir.at("app");
    std::fs::create_dir(&app).unwrap();
    git(&app, "init -q");
    for name in 0..200 {
        dir.write(&format!("app/{name}"), "x");
    }
    let place = find(&app, Path::new("/"), &Disk::default()).unwrap();
    let changes = look(&place, &Arc::new(AtomicBool::new(true)));
    assert!(changes.is_none_or(|c| c.more.partial && c.untracked <= 200));
    assert_eq!(seen(&app).1.untracked, 200);
}

/// An index and a `HEAD` that anybody can have written.
#[test]
fn garbage_in_a_repository() {
    let dir = Folder::new("garbage");
    let app = dir.at("app");
    std::fs::create_dir(&app).unwrap();
    git(&app, "init -q");
    for name in 0..20 {
        dir.write(&format!("app/{}/{name}", name % 3), "x");
    }
    git(&app, "add -A");
    git(&app, "commit -qm x");
    git(&app, "tag -a v1 -m x");
    git(&app, "pack-refs --all");
    let place = find(&app, Path::new("/"), &Disk::default()).unwrap();
    let mut dice = Dice(11);
    for file in ["index", "HEAD", "packed-refs", "config"] {
        let good = std::fs::read(place.git.join(file)).unwrap();
        for _ in 0..60 {
            let mut bad = good.clone();
            for _ in 0..=dice.roll(8) {
                let at = dice.roll(bad.len());
                bad[at] = u8::try_from(dice.roll(256)).unwrap();
            }
            bad.truncate(bad.len() - dice.roll(bad.len()) * dice.roll(2));
            std::fs::write(place.git.join(file), bad).unwrap();
            let _ = (head(&place), limited(&place));
        }
        std::fs::write(place.git.join(file), good).unwrap();
    }
    assert_eq!(limited(&place).unwrap().more.tag.as_deref(), Some("v1"));
}
