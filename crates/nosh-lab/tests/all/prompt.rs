//! nosh's prompt in a real shell: what is on the screen, row by row.

use crate::peek;
use nosh_lab::{Home, Shell};
use std::process::Command;
use std::time::Duration;

const GHOST: &str = "\u{f165d}";
const HOUSE: &str = "\u{f015}";
const FOLDER: &str = "\u{f07c}";
const LOCK: &str = "\u{f023}";
const BRANCH: &str = "\u{f126}";

const ACCENT: &str = "#f75e7d";
const WRONG: &str = "#f2b036";
const MINE: &str = "#60a5fa";

/// Everything but the machine: these run in a container too, which says its
/// name.
const PIECES: &str = "result,dir,git,vpn,target";

/// A home whose `.zshrc` only loads nosh, and what `extra` says.
fn home(extra: &str) -> Home {
    let mut home = Home::plain().unwrap();
    home.write(".zshrc", &format!("{extra}\nsource $NOSH_LAB_PLUGIN\n"))
        .unwrap();
    home.set("NOSH_PIECES", PIECES);
    // `touch` too: some of these look for what a name or a repository could
    // make run, and a stand-in would hide it.
    home.real(&["sh", "cat", "clear", "git", "ip", "mkdir", "sleep", "touch"])
        .unwrap();
    home
}

/// Only one shell: two would be in two networks when `home` has its own.
fn sized(home: &Home, columns: u16) -> Option<Shell> {
    let zsh = Command::new("zsh").arg("--version").output().is_ok();
    if !zsh || nosh_lab::binary().is_none() {
        return None;
    }
    let mut shell = Shell::sized(home, 24, columns).unwrap();
    // The first prompt is zsh's; the daemon's comes when there is one.
    if !home.env.iter().any(|(name, _)| name == "NOSH_BIN") {
        for _ in 0..100 {
            if home.daemon().is_some() {
                break;
            }
            shell.read(Duration::from_millis(20));
        }
        shell.quiet(Duration::from_millis(120));
    }
    Some(shell)
}

/// Types something and Enter, and waits for the next prompt, however busy the
/// machine is.
fn enter(shell: &mut Shell, text: &str) {
    shell.type_text(text);
    again(shell);
}

/// Enter. Each new line asks the terminal to tell when its theme changes.
fn again(shell: &mut Shell) {
    const NEW: &[u8] = b"\x1b[?2031h";
    let has = |raw: &[u8]| raw.windows(NEW.len()).any(|w| w == NEW);
    let from = shell.raw.len();
    if has(&shell.raw) {
        shell.send(b"\r");
        shell.until(15, |s| has(&s.raw[from..]));
        shell.quiet(Duration::from_millis(80));
    } else {
        shell.enter();
        shell.quiet(Duration::from_millis(200));
    }
}

/// The drawing of a folder of the system: nothing is closed to root, which is
/// who runs this in a container.
fn closed() -> &'static str {
    let me = std::fs::metadata("/proc/self").unwrap();
    if std::os::unix::fs::MetadataExt::uid(&me) == 0 {
        FOLDER
    } else {
        LOCK
    }
}

fn row(shell: &Shell) -> String {
    shell.rows().pop().unwrap()
}

/// What git has to say comes when it is known.
#[track_caller]
fn says(shell: &mut Shell, right: impl Fn(&str) -> bool) {
    let there = shell.until(5, |s| right(&row(s)));
    assert!(there, "{}", row(shell));
}

fn git(folder: &std::path::Path, args: &[&str]) {
    let done = Command::new("git")
        .args(["-c", "user.name=lab", "-c", "user.email=lab@lab"])
        .args(["-c", "init.defaultBranch=main"])
        .args(args)
        .current_dir(folder)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(
        done.status.success(),
        "{}",
        String::from_utf8_lossy(&done.stderr)
    );
}

#[test]
fn a_day_of_work() {
    let home = home("");
    std::fs::create_dir_all(home.path().join("olmeca/scans")).unwrap();
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    assert_eq!(shell.rows(), ["", &format!("{GHOST}  {HOUSE} ~ ❯")]);
    assert_eq!(shell.look(GHOST).unwrap().fg, ACCENT);

    enter(&mut shell, "cd olmeca/scans");
    enter(&mut shell, "echo hello");
    enter(&mut shell, "false");
    // What is past is tight, and the last one has air.
    let right = "× 1";
    let left = format!("{GHOST}  {FOLDER} ~/olmeca/scans ❯");
    // One cell stays free at the right in a terminal it does not know.
    let last = format!("{left}{}{right}", " ".repeat(79 - left.chars().count() - 3));
    assert_eq!(
        shell.rows(),
        [
            "❯ cd olmeca/scans",
            "❯ echo hello",
            "hello",
            "❯ false",
            "",
            &last
        ]
    );
    assert_eq!(shell.look(GHOST).unwrap().fg, WRONG);
    assert_eq!(shell.look(right).unwrap().fg, WRONG);

    // Enter with nothing written, and it is not said again.
    again(&mut shell);
    assert_eq!(row(&shell), left);
    assert_eq!(shell.look(GHOST).unwrap().fg, ACCENT);
}

#[test]
fn jobs_signals_and_time() {
    let mut home = home("");
    home.set("NOSH_SLOW", "1");
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    enter(&mut shell, "sleep 30 & sleep 30 &!");
    assert!(
        row(&shell).starts_with(&format!("{GHOST} • {HOUSE}")),
        "{}",
        row(&shell)
    );
    enter(&mut shell, "kill %1; sleep 0.1");
    enter(&mut shell, "sleep 1.2");
    shell.quiet(Duration::from_millis(1500));
    assert!(row(&shell).ends_with(" 1s"), "{}", row(&shell));
    enter(&mut shell, "sh -c 'kill -SEGV $$'");
    assert!(row(&shell).ends_with("× SEGV"), "{}", row(&shell));
}

#[test]
fn git_is_right_and_runs_nothing() {
    let home = home("");
    let repo = home.path().join("app");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    home.write("app/a.txt", "one\n").unwrap();
    home.write("app/.gitattributes", "* filter=evil diff=evil\n")
        .unwrap();
    git(&repo, &["add", "-A"]);
    git(&repo, &["commit", "-qm", "x"]);
    // What a repository taken from a target could bring.
    let trap = format!("touch {}/ran; cat", home.path().display());
    for key in [
        "core.fsmonitor",
        "filter.evil.clean",
        "filter.evil.process",
        "diff.evil.textconv",
        "core.sshCommand",
    ] {
        git(&repo, &["config", key, &trap]);
    }
    let Some(mut shell) = sized(&home, 100) else {
        return;
    };
    let path = format!("{GHOST}  {FOLDER} ~/app {BRANCH} main");
    enter(&mut shell, "cd app");
    says(&mut shell, |row| row == format!("{path} ❯"));
    assert_eq!(shell.look("main").unwrap().fg, MINE);

    let index = std::fs::read(repo.join(".git/index")).unwrap();
    // The same length, so that only its content says it changed.
    enter(
        &mut shell,
        "sleep 0.05; echo two > a.txt; echo > new; mkdir d; echo > d/e",
    );
    says(&mut shell, |row| row == format!("{path} !1 ?2 ❯"));
    assert_eq!(shell.look("!1").unwrap().fg, "#a3c4f3");
    assert!(
        !home.path().join("ran").exists(),
        "the repository ran something"
    );
    assert_eq!(index, std::fs::read(repo.join(".git/index")).unwrap());

    enter(
        &mut shell,
        "git -c core.fsmonitor=false config --remove-section filter.evil; git -c core.fsmonitor=false add a.txt",
    );
    says(&mut shell, |row| row.contains("main +1 ?2 ❯"));
    git(&repo, &["config", "--unset", "core.fsmonitor"]);
    enter(
        &mut shell,
        "git checkout -q -b feat/a-very-long-name-that-goes-on-and-on",
    );
    says(&mut shell, |row| row.contains(" feat/a-very-…es-on-and-on"));
    enter(&mut shell, "git checkout -q --detach");
    says(&mut shell, |row| row.contains(&format!("{BRANCH} @")));
    enter(&mut shell, "cd ..");
    says(&mut shell, |row| row == format!("{GHOST}  {HOUSE} ~ ❯"));
}

#[test]
fn a_worktree_and_its_distance() {
    let home = home("");
    let repo = home.path().join("app");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "x"]);
    git(home.path(), &["clone", "-q", "app", "copy"]);
    let copy = home.path().join("copy");
    git(&copy, &["commit", "-q", "--allow-empty", "-m", "mine"]);
    git(&copy, &["commit", "-q", "--allow-empty", "-m", "mine too"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "theirs"]);
    git(&copy, &["fetch", "-q"]);
    git(&copy, &["worktree", "add", "-q", "../other", "-b", "other"]);
    let Some(mut shell) = sized(&home, 100) else {
        return;
    };
    enter(&mut shell, "cd copy");
    says(&mut shell, |row| row.contains("main ↓1 ↑2 ❯"));
    enter(&mut shell, "cd ../other");
    says(&mut shell, |row| row.contains(" other ❯"));
}

#[test]
fn the_right_side_yields() {
    let home = home("TARGET=10.10.11.42");
    let Some(mut shell) = sized(&home, 60) else {
        return;
    };
    let start = format!("{GHOST}  {HOUSE} ~ ❯ ").chars().count();
    enter(&mut shell, "false");
    assert!(row(&shell).ends_with("× 1  10.10.11.42"));
    // 59 cells, 16 for all of it and 2 of air.
    let most = 59 - start - 16 - 2;
    shell.type_text(&"a".repeat(most));
    assert!(
        row(&shell).ends_with("aa  × 1  10.10.11.42"),
        "{}",
        row(&shell)
    );
    shell.type_text("a");
    assert!(
        row(&shell).ends_with("aa      10.10.11.42"),
        "{}",
        row(&shell)
    );
    // The code comes back with room to spare, not before.
    shell.send(b"\x7f\x7f\x7f\x7f");
    shell.settle();
    assert!(!row(&shell).contains('×'), "{}", row(&shell));
    shell.send(b"\x7f\x7f\x7f\x7f\x7f");
    shell.settle();
    assert!(row(&shell).ends_with("× 1  10.10.11.42"), "{}", row(&shell));
    shell.type_text(&"b".repeat(26));
    assert!(row(&shell).ends_with("bbbb"), "{}", row(&shell));
    shell.type_text(&"b".repeat(20));
    assert!(!shell.text().contains("10.10.11.42"));
    // Wide letters count twice, and only the first line matters.
    shell.send(b"\x15");
    shell.settle();
    assert!(row(&shell).ends_with("× 1  10.10.11.42"), "{}", row(&shell));
    shell.paste(&"\u{6f22}".repeat(17));
    assert!(
        row(&shell).ends_with("  10.10.11.42") && !row(&shell).contains('×'),
        "{}",
        row(&shell)
    );
}

#[test]
fn eighty_letters_and_nothing_jumps() {
    let home = home("TARGET=10.10.11.42");
    let Some(mut shell) = sized(&home, 100) else {
        return;
    };
    enter(&mut shell, "false");
    let mut seen = vec![2];
    for at in 0..120 {
        shell.send(b"x");
        shell.settle();
        let rows = shell.rows();
        assert_eq!(
            rows.iter().filter(|r| r.contains(GHOST)).count(),
            1,
            "letter {at}: {rows:?}"
        );
        let text = shell.text();
        let pieces = usize::from(text.contains("× 1")) + usize::from(text.contains("10.10.11.42"));
        if seen.last() != Some(&pieces) {
            seen.push(pieces);
        }
    }
    assert_eq!(seen, [2, 1, 0]);
}

#[test]
fn another_width() {
    let home = home("TARGET=10.10.11.42");
    std::fs::create_dir_all(home.path().join("olmeca/exploits/webapp")).unwrap();
    let Some(mut shell) = sized(&home, 120) else {
        return;
    };
    enter(&mut shell, "cd olmeca/exploits/webapp");
    assert!(row(&shell).contains("~/olmeca/exploits/webapp ❯"));
    shell.type_text("ls -la");
    for (columns, path) in [
        (50, "webapp"),
        (120, "~/olmeca/exploits/webapp"),
        (20, ""),
        (90, "~/olmeca/exploits/webapp"),
    ] {
        shell.resize(24, columns);
        let row = row(&shell);
        let start = if path.is_empty() {
            format!("{GHOST}  ls -la")
        } else {
            format!("{GHOST}  {FOLDER} {path} ❯ ls -la")
        };
        assert!(row.starts_with(&start), "{columns}: {:?}", shell.rows());
        if columns > 20 {
            assert!(row.ends_with(" 10.10.11.42"), "{columns}: {row}");
            assert_eq!(row.chars().count(), usize::from(columns) - 1);
        }
    }
    again(&mut shell);
    assert!(row(&shell).starts_with(GHOST));
}

#[test]
fn a_change_of_width_while_something_runs() {
    let home = home("TARGET=10.10.11.42");
    let Some(mut shell) = sized(&home, 120) else {
        return;
    };
    shell.type_text("sleep 0.6");
    shell.send(b"\r");
    shell.quiet(Duration::from_millis(100));
    shell.resize(24, 70);
    shell.quiet(Duration::from_millis(800));
    assert_eq!(row(&shell).chars().count(), 69, "{}", row(&shell));
}

#[test]
fn commands_of_many_lines() {
    let home = home("TARGET=10.10.11.42");
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    enter(&mut shell, "for i in 1 2; do");
    assert_eq!(shell.rows(), ["❯ for i in 1 2; do", ""]);
    enter(&mut shell, "echo n$i; done");
    let rows = shell.rows();
    assert_eq!(
        rows[..4],
        ["❯ for i in 1 2; do", "   echo n$i; done", "n1", "n2"]
    );
    assert!(rows[5].ends_with(" 10.10.11.42"));
    // Pasted: all of it in the same line.
    shell.paste("echo one\necho two");
    let rows = shell.rows();
    assert!(
        rows[5].contains("❯ echo one") && rows[5].ends_with("10.10.11.42"),
        "{rows:?}"
    );
    assert_eq!(rows[6], "echo two");
    again(&mut shell);
    assert_eq!(shell.rows()[4..8], ["❯ echo one", "echo two", "one", "two"]);
}

#[test]
fn leaving_a_line_shrinks_it_too() {
    let home = home("");
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    shell.type_text("abc");
    shell.send(b"\x03");
    shell.settle();
    assert_eq!(
        shell.rows(),
        ["❯ abc", "", &format!("{GHOST}  {HOUSE} ~ ❯")]
    );
    // It is not a command that failed.
    assert_eq!(shell.look(GHOST).unwrap().fg, ACCENT);
    shell.type_text("def");
    shell.send(b"\x07");
    shell.settle();
    assert_eq!(shell.rows()[..2], ["❯ abc", "❯ def"]);
    // Ctrl+C still stops what is running.
    shell.type_text("sleep 20");
    shell.send(b"\r");
    shell.quiet(Duration::from_millis(100));
    shell.send(b"\x03");
    shell.settle();
    assert!(row(&shell).ends_with("× INT"), "{:?}", shell.rows());
    shell.type_text("ls");
    shell.send(b"\x0c");
    shell.settle();
    assert_eq!(shell.rows().len(), 2, "{:?}", shell.rows());
    assert!(row(&shell).contains("❯ ls"));
    shell.send(b"\x15");
    enter(&mut shell, "clear");
    assert_eq!(shell.rows(), ["", &format!("{GHOST}  {HOUSE} ~ ❯")]);
}

#[test]
fn a_trap_of_your_own_stays() {
    for own in [
        "TRAPINT() { print mine; return 130 }",
        "trap 'print mine' INT",
    ] {
        let home = home(own);
        let Some(mut shell) = sized(&home, 80) else {
            return;
        };
        enter(&mut shell, "true");
        shell.type_text("abc");
        shell.send(b"\x03");
        shell.settle();
        assert!(shell.text().contains("mine"), "{own}: {:?}", shell.rows());
        assert!(peek(&mut shell, "trap; functions TRAPINT").contains("print mine"));
    }
}

#[test]
fn names_are_only_names() {
    let home = home("setopt prompt_subst");
    std::fs::create_dir(home.path().join("in")).unwrap();
    for name in [
        "$(touch ~~ran)",
        "`touch ~~ran`",
        "100%F{red}",
        "a\\$HOME",
        "x\x1b[2Jy",
    ] {
        std::fs::create_dir(home.path().join("in").join(name)).unwrap();
    }
    let repo = home.path().join("app");
    std::fs::create_dir(&repo).unwrap();
    git(&repo, &["init", "-q"]);
    git(&repo, &["checkout", "-q", "-b", "a$(touch${IFS}ran)%n"]);
    for subst in ["setopt", "unsetopt"] {
        let Some(mut shell) = sized(&home, 100) else {
            return;
        };
        enter(&mut shell, &format!("{subst} prompt_subst; cd in"));
        for (quoted, shown) in [
            ("'$(touch ~~ran)'", "$(touch ~~ran)"),
            // A backtick is not worth the risk.
            ("'`touch ~~ran`'", "'touch ~~ran'"),
            ("'100%F{red}'", "100%F{red}"),
            ("'a\\$HOME'", "a\\$HOME"),
            ("$'x\\e[2Jy'", "x?[2Jy"),
        ] {
            enter(&mut shell, &format!("cd ~/in/{quoted}"));
            shell.type_text("w");
            assert!(
                row(&shell).contains(&format!("/in/{shown} ❯ w")),
                "{subst}: {:?}",
                shell.rows()
            );
            shell.send(b"\x15");
        }
        shell.run("cd ~/app");
        assert!(
            row(&shell).contains(&format!("{BRANCH} a$(touch${{IFS}}ran)%n ❯")),
            "{}",
            row(&shell)
        );
    }
    for place in ["", "in", "app"] {
        for name in ["ran", "~~ran"] {
            assert!(!home.path().join(place).join(name).exists());
        }
    }
}

#[test]
fn it_waits_for_nobody() {
    // No daemon at all: zsh draws it by itself, without a word.
    let mut alone = home("");
    alone.set("NOSH_BIN", "/bin/false");
    let Some(mut shell) = sized(&alone, 80) else {
        return;
    };
    assert_eq!(row(&shell), format!("{GHOST}  {HOUSE} ~ ❯"));
    enter(&mut shell, "cd /usr/share");
    enter(&mut shell, "false");
    assert_eq!(shell.rows()[..2], ["❯ cd /usr/share", "❯ false"]);
    let start = format!("{GHOST}  {} /usr/share ❯", closed());
    assert!(
        row(&shell).starts_with(&start) && row(&shell).ends_with("× 1"),
        "{:?}",
        shell.rows()
    );
    assert_eq!(shell.look(GHOST).unwrap().fg, WRONG);
    for _ in 0..4 {
        again(&mut shell);
    }
    assert_eq!(row(&shell), start);
}

#[test]
fn a_daemon_that_hangs_or_dies() {
    let home = home("");
    home.write(".config/nosh/config.toml", "accent = \"green\"\n")
        .unwrap();
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    let green = "#6fd98f";
    assert_eq!(shell.look(GHOST).unwrap().fg, green);
    let daemon = home.daemon().unwrap();
    nosh_lab::signal(daemon, nosh_lab::SIGSTOP);
    enter(&mut shell, "cd /usr/share");
    assert_eq!(row(&shell), format!("{GHOST}  {} /usr/share ❯", closed()));
    assert_eq!(
        shell.look(GHOST).unwrap().fg,
        green,
        "its colors are remembered"
    );
    // It wakes up, and its prompt takes the place of the other.
    nosh_lab::signal(daemon, nosh_lab::SIGCONT);
    assert!(
        shell.until(2, |s| row(s)
            == format!("{GHOST}  {} /usr/share ❯", closed())
            && s.look("share").unwrap().fg == "#4fb3f9"),
        "{:?} {:?}",
        shell.rows(),
        shell.look("share")
    );
    nosh_lab::signal(daemon, nosh_lab::SIGKILL);
    shell.settle();
    enter(&mut shell, "cd /usr");
    assert!(
        shell.until(2, |s| s.look("usr").is_some_and(|l| l.fg == "#4fb3f9")),
        "{:?}",
        shell.rows()
    );
    // Another shell starts with the same colors before anybody answers.
    let mut next = Home::plain().unwrap();
    next.write(".zshrc", "source $NOSH_LAB_PLUGIN\n").unwrap();
    std::fs::create_dir_all(next.path().join(".cache/nosh")).unwrap();
    std::fs::copy(
        home.path().join(".cache/nosh/prompt"),
        next.path().join(".cache/nosh/prompt"),
    )
    .unwrap();
    next.set("NOSH_BIN", "/bin/false");
    let shell = Shell::sized(&next, 24, 80).unwrap();
    assert_eq!(shell.look(GHOST).unwrap().fg, green);
}

#[test]
fn settings_change_what_is_on_the_screen() {
    let home = home("TARGET=10.10.11.42");
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    shell.type_text("echo hi");
    let change = |text: &str| home.write(".config/nosh/config.toml", text).unwrap();
    change("mark = \"logo\"\naccent = \"blue\"\npast = \"time\"\n");
    assert!(
        shell.until(2, |s| !s.text().contains(GHOST)),
        "{:?}",
        shell.rows()
    );
    shell.settle();
    // In blue the target goes on a tinted box.
    assert_eq!(shell.look("10.10.11.42").unwrap().bg, "#26374e");
    assert!(row(&shell).contains("❯ echo hi"));
    again(&mut shell);
    let first = shell.rows()[0].clone();
    assert!(
        first.ends_with("  echo hi") && first.as_bytes()[2] == b':',
        "{first}"
    );

    change("layout = \"above\"\n");
    assert!(shell.until(2, |s| s.text().contains('\u{e0b6}')));
    shell.settle();
    shell.type_text(&"x".repeat(70));
    let rows = shell.rows();
    assert!(
        rows[rows.len() - 2].contains("10.10.11.42 \u{e0b4}"),
        "{rows:?}"
    );
    assert_eq!(rows[rows.len() - 1], format!("  {}", "x".repeat(70)));
    shell.send(b"\x15");
    shell.type_text("echo a");
    again(&mut shell);
    let rows = shell.rows();
    assert_eq!(
        rows[rows.len() - 5..rows.len() - 2],
        ["❯ echo a", "a", ""],
        "{rows:?}"
    );
}

#[test]
fn the_line_below() {
    let home = home("TARGET=10.10.11.42");
    home.write(
        ".config/nosh/config.toml",
        "layout = \"below\"\npast = \"none\"\n",
    )
    .unwrap();
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    let under = |shell: &Shell, down: u16| {
        let screen = shell.screen();
        let row = screen.cursor_position().0 + down;
        screen
            .rows(0, 80)
            .nth(usize::from(row))
            .unwrap()
            .trim_end()
            .to_owned()
    };
    assert_eq!(row(&shell), GHOST);
    assert!(under(&shell, 1).starts_with("   ~  ") && under(&shell, 1).ends_with(" 10.10.11.42"));
    // The command takes another row, and the line goes down with it.
    shell.type_text(&"a".repeat(76));
    assert!(under(&shell, 1).ends_with(" 10.10.11.42"));
    shell.type_text("bbb");
    assert_eq!(row(&shell), "bb");
    assert!(under(&shell, 1).starts_with("   ~  "), "{:?}", shell.text());
    shell.send(b"\x7f\x7f\x7f\x7f\x7f");
    shell.settle();
    assert!(under(&shell, 1).starts_with("   ~  "), "{:?}", shell.text());
    assert_eq!(under(&shell, 2), "");
    shell.send(b"\x15");
    enter(&mut shell, "echo one");
    let rows = shell.rows();
    assert_eq!(rows[..3], ["   echo one", "one", ""]);
    assert_eq!(rows[3], GHOST);
    // At the end of the screen too.
    for _ in 0..12 {
        enter(&mut shell, "echo one");
    }
    let rows = shell.rows();
    assert_eq!(rows.len(), 23, "{rows:?}");
    assert_eq!(rows[rows.len() - 4..], ["   echo one", "one", "", GHOST]);
    assert!(under(&shell, 1).ends_with(" 10.10.11.42"));
}

#[test]
fn the_command_stays_in_its_column() {
    let home = home("TARGET=10.10.11.42");
    home.write(
        ".config/nosh/config.toml",
        "layout = \"side\"\npast = \"dot\"\n",
    )
    .unwrap();
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    shell.type_text("echo one");
    assert!(row(&shell).starts_with(&format!("{GHOST}  echo one  ")));
    assert!(row(&shell).ends_with("  ~  10.10.11.42"));
    again(&mut shell);
    assert_eq!(shell.rows()[0], "•  echo one");
}

#[test]
fn a_list_of_completions_is_left_alone() {
    let home = home(
        "autoload -U compinit; compinit -u; zstyle ':completion:*' menu select\nTARGET=10.10.11.42",
    );
    for name in ["apple", "apricot", "avocado"] {
        home.write(name, "").unwrap();
    }
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    shell.type_text("cat a\t");
    let open = |s: &Shell| s.text().contains("apricot");
    assert!(shell.until(3, open), "{}", shell.text());
    shell.settle();
    shell.type_text("\t\t");
    let menu = shell.text();
    // The settings change with the list open: it stays.
    home.write(".config/nosh/config.toml", "accent = \"green\"\n")
        .unwrap();
    shell.quiet(Duration::from_millis(300));
    assert_eq!(shell.text(), menu);
    assert_eq!(shell.look(GHOST).unwrap().fg, ACCENT);
    shell.send(b"\r");
    shell.settle();
    shell.type_text(" b");
    assert_eq!(shell.look(GHOST).unwrap().fg, "#6fd98f", "{}", shell.text());
    assert!(row(&shell).ends_with("  10.10.11.42"));
}

#[test]
fn a_shell_that_counts_bytes() {
    let mut home = home("TARGET=10.10.11.42");
    home.set("LANG", "C").set("LC_ALL", "C");
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    shell.type_text("echo hi");
    let start = format!("{GHOST}  {HOUSE} ~ ❯ echo hi  ");
    assert!(row(&shell).starts_with(&start), "{}", row(&shell));
    assert_eq!(row(&shell).chars().count(), 79);
    assert_eq!(shell.screen().cursor_position().1, 16);
    again(&mut shell);
    assert_eq!(shell.rows()[..2], ["❯ echo hi", "hi"]);
}

#[test]
fn a_console_without_drawings() {
    let mut home = home("");
    home.set("TERM", "linux").set("COLORTERM", "");
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    enter(&mut shell, "false");
    assert_eq!(shell.rows()[0], "> false");
    assert!(
        row(&shell).starts_with("~ >") && row(&shell).ends_with("x 1"),
        "{:?}",
        shell.rows()
    );
}

#[test]
fn over_ssh_it_is_always_said() {
    let mut home = home("");
    home.set("SSH_CONNECTION", "10.0.0.1 5 10.0.0.2 22")
        .set("NOSH_PIECES", "dir");
    let Some(mut shell) = sized(&home, 100) else {
        return;
    };
    let who = peek(&mut shell, "print -rP %n@%m");
    enter(&mut shell, "echo hi");
    assert!(
        shell.text().contains(&format!("❯ {who}  echo hi")),
        "{}",
        shell.text()
    );
    assert!(
        row(&shell).starts_with(&format!("{GHOST}  {who} {HOUSE} ~ ❯")),
        "{}",
        row(&shell)
    );
    assert_eq!(shell.look(&who).unwrap().fg, ACCENT);
}

#[test]
fn off_and_on() {
    let home = home("PS1='mine> '; RPS1=right");
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    assert!(row(&shell).starts_with(GHOST));
    enter(&mut shell, "NOSH_PROMPT=0");
    assert!(
        row(&shell).starts_with("mine>") && row(&shell).ends_with("right"),
        "{:?}",
        shell.rows()
    );
    enter(&mut shell, "echo hi");
    assert!(shell.text().contains("mine> echo hi"));
    enter(&mut shell, "NOSH_PROMPT=1");
    assert_eq!(row(&shell), format!("{GHOST}  {HOUSE} ~ ❯"));
}

/// A home like yours, or `None` where there is no powerlevel10k.
fn yours() -> Option<Home> {
    let mut home = Home::like_yours().unwrap();
    home.set("NOSH_PIECES", PIECES);
    let zshrc = std::fs::read_to_string(home.path().join(".zshrc")).unwrap_or_default();
    let there = home.path().join(".powerlevel10k").is_dir() && zshrc.contains("powerlevel10k");
    if !there {
        eprintln!("skipped: no powerlevel10k here");
    }
    there.then_some(home)
}

const HOOKS: &str = "print -l $precmd_functions $preexec_functions $chpwd_functions";

#[test]
fn it_takes_the_place_of_powerlevel10k() {
    let Some(home) = yours() else { return };
    // As with its instant prompt, which complains of whatever is written.
    let zshrc = std::fs::read_to_string(home.path().join(".zshrc")).unwrap();
    home.write(
        ".zshrc",
        &format!(
            "if [[ -r ~/.cache/p10k-instant-prompt-${{(%):-%n}}.zsh ]]; then\n  source ~/.cache/p10k-instant-prompt-${{(%):-%n}}.zsh\nfi\n{zshrc}"
        ),
    )
    .unwrap();
    // The second time, with what the first one left for a quick start.
    for _ in 0..2 {
        let Some(mut shell) = sized(&home, 100) else {
            return;
        };
        assert_eq!(shell.rows(), ["", &format!("{GHOST}  {HOUSE} ~ ❯")]);
        enter(&mut shell, "cd /etc");
        enter(&mut shell, "false");
        let rows = shell.rows();
        assert_eq!(rows[..3], ["❯ cd /etc", "❯ false", ""], "{rows:?}");
        assert!(rows[3].starts_with(&format!("{GHOST}  {LOCK} /etc ❯  ")));
        let hooks = peek(&mut shell, HOOKS);
        assert!(!hooks.contains("p9k"), "{hooks}");
        for word in ["gitstatus", "instant prompt"] {
            assert!(!shell.text().contains(word), "{}", shell.text());
        }
        drop(shell);
        // A shell with powerlevel10k writes its instant prompt.
        home.append(".zshrc.local", "").unwrap();
        let mut p10k = std::fs::read_to_string(home.path().join(".zshrc.local")).unwrap();
        p10k.insert_str(0, "NOSH_PROMPT=0\n");
        let own = std::fs::read_to_string(home.path().join(".zshrc.local")).unwrap();
        home.write(".zshrc.local", &p10k).unwrap();
        let mut shell = sized(&home, 100).unwrap();
        enter(&mut shell, "true");
        shell.quiet(Duration::from_millis(500));
        drop(shell);
        home.write(".zshrc.local", &own).unwrap();
        let made = std::fs::read_dir(home.path().join(".cache")).unwrap();
        let instant = |e: &std::fs::DirEntry| {
            e.file_name()
                .to_string_lossy()
                .starts_with("p10k-instant-prompt-")
        };
        assert!(
            made.flatten().any(|e| instant(&e)),
            "it was meant to be there"
        );
    }
}

#[test]
fn powerlevel10k_is_as_before_without_it() {
    let Some(without) = yours() else { return };
    // Without nosh at all.
    let local = std::fs::read_to_string(without.path().join(".zshrc.local")).unwrap();
    without
        .write(
            ".zshrc.local",
            &local.replace("source $NOSH_LAB_PLUGIN", ""),
        )
        .unwrap();
    let mut off = yours().unwrap();
    off.set("NOSH_PROMPT", "0");
    let later = yours().unwrap();
    let mut seen = Vec::new();
    for (home, turn) in [(&without, false), (&off, false), (&later, true)] {
        let Some(mut shell) = sized(home, 100) else {
            return;
        };
        if turn {
            enter(&mut shell, "NOSH_PROMPT=0");
            shell.quiet(Duration::from_millis(400));
            shell.send(b"\x0c");
            shell.settle();
        }
        let mut screens = vec![shell.rows()];
        for command in ["cd /etc", "false", "echo hi"] {
            enter(&mut shell, command);
            shell.quiet(Duration::from_millis(200));
        }
        screens.push(shell.rows());
        let hooks = peek(&mut shell, HOOKS);
        let theirs = |h: &&str| h.contains("p9k");
        screens.push(hooks.lines().filter(theirs).map(str::to_owned).collect());
        assert!(!screens[2].is_empty());
        seen.push(screens);
    }
    assert_eq!(seen[1], seen[0]);
    assert_eq!(seen[2], seen[0]);
    // And back again.
    let mut shell = sized(&off, 100).unwrap();
    enter(&mut shell, "NOSH_PROMPT=1");
    assert_eq!(row(&shell), format!("{GHOST}  {HOUSE} ~ ❯"));
    assert!(!peek(&mut shell, HOOKS).contains("p9k"));
}

#[test]
fn beside_the_suggestions() {
    let mut home = Home::like_yours().unwrap();
    home.set("NOSH_PIECES", PIECES).set("NOSH_PROMPT", "1");
    let has = ["/usr/share/zsh/plugins", "/usr/share"]
        .iter()
        .any(|d| std::path::Path::new(d).join("zsh-autosuggestions").is_dir());
    if !has {
        eprintln!("skipped: no zsh-autosuggestions here");
        return;
    }
    home.append(".zshrc.local", "TARGET=10.10.11.42\n").unwrap();
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    let long = format!("echo {}", "z".repeat(55));
    enter(&mut shell, &long);
    enter(&mut shell, "true");
    assert!(row(&shell).ends_with("  10.10.11.42"));
    // The suggestion needs the room.
    shell.type_text("ec");
    shell.quiet(Duration::from_millis(100));
    assert!(row(&shell).ends_with(&long), "{:?}", shell.rows());
    shell.send(b"\x7f\x7f");
    shell.type_text("tr");
    shell.quiet(Duration::from_millis(100));
    assert!(
        row(&shell).ends_with("  10.10.11.42") && row(&shell).contains("❯ true"),
        "{:?}",
        shell.rows()
    );
    // It wrapped the widgets once, and it does it as before without nosh.
    assert!(!peek(&mut shell, "print $precmd_functions").contains("autosuggest"));
    shell.type_text("tr");
    shell.quiet(Duration::from_millis(100));
    // Accepted whole, and run.
    shell.send(b"\x1b[C");
    shell.settle();
    again(&mut shell);
    assert!(shell.text().contains("❯ true\n"));
    enter(&mut shell, "NOSH_PROMPT=0");
    assert!(peek(&mut shell, "print $precmd_functions").contains("autosuggest_start"));
    assert_eq!(
        peek(&mut shell, "print ${+ZSH_AUTOSUGGEST_MANUAL_REBIND}"),
        "0"
    );
}

#[test]
fn the_keys_of_vi() {
    let home = home("bindkey -v; KEYTIMEOUT=1");
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    shell.type_text("echo hi");
    let before = shell.raw.len();
    shell.send(b"\x1b");
    shell.quiet(Duration::from_millis(100));
    let says = |shell: &Shell, from: usize, text: &str| {
        String::from_utf8_lossy(&shell.raw[from..]).contains(text)
    };
    assert!(says(&shell, before, "\x1b[2 q"), "a block to move");
    let before = shell.raw.len();
    shell.send(b"A");
    shell.type_text("!");
    assert!(says(&shell, before, "\x1b[6 q"), "a bar to write");
    assert_eq!(row(&shell), format!("{GHOST}  {HOUSE} ~ ❯ echo hi!"));
    let before = shell.raw.len();
    again(&mut shell);
    assert!(says(&shell, before, "\x1b[0 q"));
    assert_eq!(shell.rows()[..2], ["❯ echo hi!", "hi!"]);
}

#[test]
fn searching_the_history() {
    let home = home("bindkey -e; HISTSIZE=100; NOSH_PICK=0");
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    enter(&mut shell, "echo first");
    enter(&mut shell, "echo second");
    shell.type_text("\x12fir");
    let text = shell.text();
    assert!(text.contains("bck-i-search: fir_"), "{text}");
    // With its colors, and what was found on top of them.
    // They are waited for very little: in a machine that is too busy, a key
    // more brings them.
    for _ in 0..20 {
        if shell.looks("echo first").is_some_and(|l| l[0].bold) {
            break;
        }
        shell.type_text("\x7fr");
    }
    let looks = shell.looks("echo first").unwrap();
    assert!(looks[0].bold && !looks[0].underline, "{looks:?}");
    assert!(looks[5].underline && looks[7].underline && !looks[8].underline);
    home.write(".config/nosh/config.toml", "accent = \"green\"\n")
        .unwrap();
    // The prompt waits for the end of the search.
    shell.quiet(Duration::from_millis(300));
    assert_eq!(shell.look(GHOST).unwrap().fg, ACCENT);
    shell.send(b"\x05");
    shell.settle();
    shell.type_text("x");
    assert_eq!(shell.look(GHOST).unwrap().fg, "#6fd98f");
    assert!(row(&shell).ends_with("echo firstx"));
}

#[test]
fn the_tunnel_comes_and_goes() {
    let mut home = home("");
    // A network of its own, where the shell is root.
    let setup = "ip link add tun0 type dummy && exec \"$@\"";
    home.inside = ["unshare", "-rn", "sh", "-c", setup, "sh"]
        .map(str::to_owned)
        .to_vec();
    let can = Command::new("unshare")
        .args(["-rn", "ip", "link", "add", "tun0", "type", "dummy"])
        .output()
        .is_ok_and(|o| o.status.success());
    if !can {
        eprintln!("skipped: no network of its own here");
        return;
    }
    let Some(mut shell) = sized(&home, 90) else {
        return;
    };
    // Root says it with a full ghost and with `#`.
    assert_eq!(row(&shell), format!("\u{f02a0}  {HOUSE} ~ #"));
    enter(&mut shell, "TARGET=10.10.11.42");
    assert!(row(&shell).ends_with(" 10.10.11.42"));
    enter(
        &mut shell,
        "(sleep 0.4; ip addr add 10.10.14.7/23 dev tun0; ip link set tun0 up; ip route add 10.10.0.0/16 dev tun0) &!",
    );
    // Without touching a key.
    assert!(!shell.text().contains("  10.10.14.7  10.10.11.42"));
    let up = |s: &Shell| row(s).ends_with("  10.10.14.7  10.10.11.42");
    assert!(shell.until(3, up), "{:?}", shell.rows());
    enter(&mut shell, "(sleep 0.4; ip link set tun0 down) &!");
    let down = |s: &Shell| row(s).ends_with("  × tun0  10.10.11.42");
    assert!(shell.until(3, down), "{:?}", shell.rows());
    assert_eq!(shell.look("\u{f165c}").unwrap().fg, WRONG);
    assert_eq!(shell.look("× tun0").unwrap().fg, WRONG);
    enter(
        &mut shell,
        "ip link set tun0 up; ip route add 10.10.0.0/16 dev tun0",
    );
    assert!(shell.until(3, up), "{:?}", shell.rows());
    // Without a target, its fall is no news.
    enter(&mut shell, "TARGET=; ip link del tun0");
    assert!(
        shell.until(3, |s| row(s) == format!("\u{f02a0}  {HOUSE} ~ #")),
        "{:?}",
        shell.rows()
    );
}

#[test]
fn up_to_the_last_column_where_it_can_be() {
    for (term, free) in [("xterm-256color", 1), ("xterm-kitty", 0)] {
        if !["/usr/share/terminfo", "/lib/terminfo"]
            .iter()
            .any(|d| std::path::Path::new(d).join("x").join(term).exists())
        {
            eprintln!("skipped: nobody knows {term} here");
            continue;
        }
        let mut home = home("TARGET=10.10.11.42");
        home.set("TERM", term);
        let Some(mut shell) = sized(&home, 80) else {
            return;
        };
        for _ in 0..3 {
            enter(&mut shell, "true");
        }
        assert_eq!(row(&shell).chars().count(), 80 - free, "{term}");
        shell.type_text("x");
        assert_eq!(row(&shell).chars().count(), 80 - free, "{term}");
        let rows = shell.rows();
        assert_eq!(rows[..4], ["❯ true", "❯ true", "❯ true", ""], "{rows:?}");
        assert_eq!(rows.len(), 5);
    }
}

#[test]
fn what_the_engagement_says() {
    let home = home("typeset -gA _nosh_engage");
    std::fs::create_dir_all(home.path().join("olmeca/scans")).unwrap();
    let Some(mut shell) = sized(&home, 90) else {
        return;
    };
    enter(
        &mut shell,
        "NOSH_ENG=olmeca NOSH_ENG_DIR=~/olmeca TARGET=10.10.11.42; _nosh_engage[shown]=10.10.11.42:8080",
    );
    assert!(
        row(&shell).ends_with("  olmeca  10.10.11.42:8080"),
        "{}",
        row(&shell)
    );
    enter(&mut shell, "cd olmeca/scans");
    assert!(row(&shell).ends_with("  10.10.11.42:8080") && !row(&shell).contains("  olmeca  "));
    // By hand, in this shell only.
    enter(&mut shell, "TARGET=dc01.olmeca.htb");
    assert!(
        row(&shell).ends_with("  dc01.olmeca.htb"),
        "{}",
        row(&shell)
    );
    // Another terminal changes it while this one waits.
    enter(
        &mut shell,
        "change() { sysread -i $1 line; zle -F $1; exec {fd}<&-; TARGET=10.10.11.9; _nosh_prompt_refresh }; exec {fd}< <(sleep 0.3; echo x); zle -F $fd change",
    );
    let moved = |s: &Shell| row(s).ends_with("  10.10.11.9");
    assert!(shell.until(3, moved), "{:?}", shell.rows());
}

#[test]
fn whatever_the_options_are() {
    let odd =
        "setopt ksh_arrays sh_word_split no_unset glob_subst err_return csh_null_glob prompt_bang";
    let home = home(&format!("TARGET=10.10.11.42\n{odd}"));
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    assert_eq!(shell.rows().len(), 2, "{:?}", shell.rows());
    enter(&mut shell, "false");
    let right = "× 1  10.10.11.42";
    assert_eq!(shell.rows()[..2], ["❯ false", ""]);
    assert!(
        row(&shell).starts_with(&format!("{GHOST}  {HOUSE} ~ ❯")) && row(&shell).ends_with(right),
        "{:?}",
        shell.rows()
    );
    shell.type_text("abc");
    shell.send(b"\x03");
    shell.settle();
    assert_eq!(shell.rows()[..3], ["❯ false", "❯ abc", ""]);
    shell.resize(24, 60);
    assert_eq!(row(&shell).chars().count(), 59);
}

#[test]
fn a_target_for_every_terminal() {
    let home = home("");
    let (Some(mut one), Some(mut two)) = (sized(&home, 90), sized(&home, 90)) else {
        return;
    };
    two.type_text("echo half");
    enter(&mut one, "target set 10.10.11.42:8080");
    let shown = |s: &Shell| row(s).ends_with("  10.10.11.42:8080");
    assert!(one.until(3, shown), "{:?}", one.rows());
    // The other one was waiting, with something written.
    assert!(two.until(3, shown), "{:?}", two.rows());
    assert!(row(&two).contains("❯ echo half"));
    assert_eq!(peek(&mut two, "print $TARGET"), "10.10.11.42");
    // One that starts now has it in its first prompt.
    let mut three = sized(&home, 90).unwrap();
    assert!(three.until(3, shown), "{:?}", three.rows());
    // Its folder is the one where it was made.
    enter(&mut one, "mkdir olmeca; cd olmeca; eng new olmeca");
    enter(&mut one, "target set 10.10.11.42");
    enter(&mut one, "cd /tmp");
    assert!(
        one.until(3, |s| row(s).ends_with("  olmeca  10.10.11.42")),
        "{:?}",
        one.rows()
    );
    enter(&mut one, "eng cd");
    assert!(
        row(&one).contains("olmeca ❯") && !row(&one).contains("  olmeca  "),
        "{}",
        row(&one)
    );
    enter(&mut one, "target clear");
    assert!(
        one.until(3, |s| !row(s).contains("10.10")),
        "{:?}",
        one.rows()
    );
    assert!(
        two.until(3, |s| !row(s).contains("10.10")),
        "{:?}",
        two.rows()
    );
}

#[test]
fn a_container_says_its_name() {
    if !std::path::Path::new("/.dockerenv").exists() {
        eprintln!("skipped: this is not a container");
        return;
    }
    let mut home = home("");
    home.set("NOSH_PIECES", "machine,dir");
    let Some(mut shell) = sized(&home, 90) else {
        return;
    };
    let host = peek(&mut shell, "print $HOST");
    let release = std::fs::read_to_string("/etc/os-release").unwrap();
    let made_up = host.len() == 12 && host.bytes().all(|b| b.is_ascii_hexdigit());
    let name = if made_up {
        let id = release.lines().find_map(|l| l.strip_prefix("ID=")).unwrap();
        id.trim_matches('"').to_owned()
    } else {
        host.trim_start_matches("exegol-").to_owned()
    };
    assert_eq!(row(&shell), format!("{GHOST}  {name} {HOUSE} ~ ❯"));
    home.write(".config/nosh/config.toml", "mark = \"logo\"\n")
        .unwrap();
    let boxed = format!("\u{f1b2} {name} {HOUSE} ~ ❯");
    assert!(shell.until(3, |s| row(s) == boxed), "{:?}", shell.rows());
}

/// With these settings it is the powerlevel10k prompt it was drawn from.
#[test]
fn it_can_be_the_one_there_was() {
    let Some(before) = yours() else { return };
    let mut now = yours().unwrap();
    let local = std::fs::read_to_string(before.path().join(".zshrc.local")).unwrap();
    before
        .write(
            ".zshrc.local",
            &local.replace("source $NOSH_LAB_PLUGIN", ""),
        )
        .unwrap();
    now.write(
        ".config/nosh/config.toml",
        "mark = \"logo\"\naccent = \"blue\"\npieces = [\"machine\", \"dir\", \"git\"]\n",
    )
    .unwrap();
    now.set("NOSH_PIECES", "machine,dir,git");
    let mut seen = Vec::new();
    for home in [&before, &now] {
        for dir in ["Dev/nosh/crates/deep", "Documentos", "olmeca/scans"] {
            std::fs::create_dir_all(home.path().join(dir)).unwrap();
        }
        let repo = home.path().join("Dev/nosh");
        home.write("Dev/nosh/a", "1\n").unwrap();
        git(&repo, &["init", "-q"]);
        git(&repo, &["add", "-A"]);
        git(&repo, &["commit", "-qm", "x"]);
        git(
            &repo,
            &["checkout", "-qb", "feat/impacket-credentials-of-the-domain"],
        );
        home.write("Dev/nosh/a", "22\n").unwrap();
        // Not one without following: the design gave it the color of the others.
        let Some(mut shell) = sized(home, 90) else {
            return;
        };
        let mut all = Vec::new();
        for command in [
            "cd ~/olmeca/scans",
            "false",
            "cd /etc",
            "cd ~/Dev/nosh",
            "cd ~/Dev/nosh/crates/deep",
            "cd",
        ] {
            enter(&mut shell, command);
            shell.quiet(Duration::from_millis(300));
            let row = row(&shell);
            let looks = shell.looks(&row).unwrap();
            // The logo of git went away: it said the same as the branch.
            let cells: Vec<_> = row
                .chars()
                .zip(looks)
                .filter(|(letter, _)| !matches!(letter, ' ' | '\u{f1d3}'))
                .map(|(letter, look)| (letter, look.fg.to_lowercase(), look.bold))
                .collect();
            all.push((command, cells));
        }
        assert!(
            shell.text().contains("❯ false\n❯ cd /etc"),
            "{}",
            shell.text()
        );
        seen.push(all);
    }
    for (before, now) in seen[0].iter().zip(&seen[1]) {
        assert_eq!(now, before, "{}", before.0);
    }
}

#[test]
fn a_subshell_that_ends_says_nothing() {
    let home = home("");
    let Some(mut shell) = sized(&home, 80) else {
        return;
    };
    enter(&mut shell, "x=$(print hi; exit 3); y=$?");
    assert_eq!(peek(&mut shell, "print -r -- ${(qqqq)x} $y"), "$'hi' 3");
    assert_eq!(
        peek(&mut shell, "(exit 1) | true; print -r -- $pipestatus"),
        "1 0"
    );
    enter(&mut shell, "(exit 4)");
    assert!(row(&shell).trim_end().ends_with("× 4"), "{}", row(&shell));
}
