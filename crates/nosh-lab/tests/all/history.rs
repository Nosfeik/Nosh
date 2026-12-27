//! What gets to the history file, and what can be called back.

use crate::engage::{anywhere, line};
use crate::{peek, shell};
use nosh_lab::{Home, SIGCONT, SIGSTOP, Shell, signal};

const HISTORY: &str = "HISTFILE=~/.zsh_history HISTSIZE=1000 SAVEHIST=1000\n";

fn home(more: &str) -> Home {
    let home = Home::plain().unwrap();
    home.real(&["env", "grep"]).unwrap();
    home.append(".zshrc", &format!("{HISTORY}{more}\n"))
        .unwrap();
    // It says what it was given, for `Up` and Enter.
    home.append(".zshrc", "mitool() { print -r -- \"got:$2:\" }\n")
        .unwrap();
    home
}

fn saved(home: &Home) -> Vec<String> {
    let text = std::fs::read_to_string(home.path().join(".zsh_history")).unwrap_or_default();
    text.lines()
        .map(|l| match l.strip_prefix(": ") {
            Some(rest) => rest.split_once(';').map_or(rest, |(_, l)| l).to_owned(),
            None => l.to_owned(),
        })
        .collect()
}

const UP: &[u8] = b"\x1b[A";

#[test]
fn a_line_of_another_terminal_finds_no_value_here() {
    let home = home("setopt share_history");
    let Some(mut one) = shell(&home) else {
        return;
    };
    let mut two = Shell::start(&home).unwrap();
    line(&mut one, "mitool --password Secreto1");
    line(&mut two, "mitool --password Secreto2");
    line(
        &mut one,
        "mitool --password Secreto1; mitool --password Secreto3",
    );
    assert_eq!(
        saved(&home),
        [
            "mitool --password $NOSH_SECRET_1",
            "mitool --password $NOSH_SECRET_2",
            "mitool --password $NOSH_SECRET_1; mitool --password $NOSH_SECRET_3",
        ]
    );
    assert_eq!(
        peek(
            &mut two,
            "print -r -- $+NOSH_SECRET_1 $NOSH_SECRET_2 $+NOSH_SECRET_3"
        ),
        "0 Secreto2 0"
    );
    drop((one, two));
    // Not after a restart either.
    home.nosh(&["quit"]).unwrap();
    let mut three = Shell::start(&home).unwrap();
    line(&mut three, "mitool --password Secreto4");
    assert_eq!(
        saved(&home).last().unwrap(),
        "mitool --password $NOSH_SECRET_4"
    );
}

#[test]
fn it_can_be_turned_off_in_a_shell() {
    let home = home("setopt inc_append_history");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    line(&mut shell, "eng new a 10.0.0.1");
    line(&mut shell, "NOSH_HISTORY=0");
    line(&mut shell, "mitool --password Secreto1");
    assert_eq!(saved(&home).last().unwrap(), "mitool --password Secreto1");
    // The log goes with the client's things: there it is hidden all the same.
    let log = home.path().join(".local/share/nosh/engagements/a/log.tsv");
    let log = || std::fs::read_to_string(&log).unwrap();
    assert!(
        log().contains("mitool --password $NOSH_SECRET\n"),
        "{}",
        log()
    );
    assert_eq!(peek(&mut shell, "print $TARGET"), "10.0.0.1");
    line(&mut shell, "NOSH_ENGAGE=0");
    line(&mut shell, "echo quiet");
    assert_eq!(peek(&mut shell, "print -r -- \"[$TARGET$NOSH_ENG]\""), "[]");
    assert!(!log().contains("quiet"));
    line(&mut shell, "unset NOSH_ENGAGE");
    assert_eq!(peek(&mut shell, "print $TARGET"), "10.0.0.1");
}

#[test]
fn a_password_does_not_reach_the_file() {
    let home = home("setopt share_history");
    let Some(mut one) = shell(&home) else {
        return;
    };
    line(&mut one, "echo one");
    line(&mut one, "mitool --password 'Ver ano!1' x");
    assert!(one.text().contains("got:Ver ano!1:"), "\n{}", one.text());
    line(&mut one, "echo two");
    line(&mut one, "mitool --password 'Ver ano!1' again");
    line(&mut one, "echo 'es Ver ano!1' >/dev/null");
    line(&mut one, "mitool --token=abcdef; mitool --token other1");
    let wanted = [
        "echo one",
        "mitool --password $NOSH_SECRET_1 x",
        "echo two",
        "mitool --password $NOSH_SECRET_1 again",
        "echo 'es '$NOSH_SECRET_1 >/dev/null",
        "mitool --token=$NOSH_SECRET_2; mitool --token $NOSH_SECRET_3",
    ];
    assert_eq!(saved(&home), wanted);

    // Called back with the arrow, it runs with the real value.
    line(&mut one, "echo three");
    for _ in 0..4 {
        one.send(UP);
        one.settle();
    }
    let last = one
        .text()
        .trim_end()
        .lines()
        .last()
        .unwrap_or_default()
        .trim_end()
        .to_owned();
    assert_eq!(last, "> mitool --password $NOSH_SECRET_1 again");
    one.enter();
    assert!(
        one.text().trim_end().ends_with("got:Ver ano!1:\n>"),
        "\n{}",
        one.text()
    );

    // Not in another shell, not in what this one runs, and not on the disk.
    let mut two = Shell::start(&home).unwrap();
    assert_eq!(peek(&mut two, "print -r -- $+NOSH_SECRET_1"), "0");
    assert_eq!(peek(&mut one, "env | grep -c 'Ver ano'"), "0");
    assert_eq!(
        peek(&mut one, "set | grep -a '^NOSH_SECRET_1'"),
        "NOSH_SECRET_1"
    );
    drop((one, two));
    assert_eq!(anywhere(&home, "Ver ano!1"), None);
}

#[test]
fn right_after_it_the_arrow_gives_the_line_as_it_was() {
    let home = home("");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    line(&mut shell, "mitool --password Secreto1");
    shell.send(UP);
    shell.settle();
    let last = shell
        .text()
        .trim_end()
        .lines()
        .last()
        .unwrap_or_default()
        .trim_end()
        .to_owned();
    assert!(
        last == "> mitool --password Secreto1" || last == "> mitool --password $NOSH_SECRET_1",
        "{last}"
    );
    shell.enter();
    assert_eq!(shell.text().matches("got:Secreto1:").count(), 2);
    drop(shell);
    assert_eq!(anywhere(&home, "Secreto1"), None, "{:?}", saved(&home));
}

#[test]
fn the_other_two_ways() {
    for (way, wanted) in [
        ("drop", &["echo a", "echo b"][..]),
        (
            "keep",
            &["echo a", "mitool --password Secreto1", "echo b"][..],
        ),
    ] {
        let home = home("setopt inc_append_history");
        home.write(
            ".config/nosh/config.toml",
            &format!("secrets = \"{way}\"\n"),
        )
        .unwrap();
        let Some(mut shell) = shell(&home) else {
            return;
        };
        for text in ["echo a", "mitool --password Secreto1", "echo b"] {
            line(&mut shell, text);
        }
        drop(shell);
        assert_eq!(saved(&home), wanted, "{way}");
    }
}

#[test]
fn a_blank_before_it_is_still_a_way_out() {
    let home = home("setopt hist_ignore_space inc_append_history");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    line(&mut shell, "eng new a");
    line(&mut shell, " mitool --password Secreto1");
    line(&mut shell, "echo b");
    assert_eq!(saved(&home), ["eng new a", "echo b"]);
    let log = home.path().join(".local/share/nosh/engagements/a/log.tsv");
    let log = std::fs::read_to_string(log).unwrap();
    assert!(!log.contains("mitool") && log.contains("echo b"), "{log}");
}

#[test]
fn a_daemon_that_does_not_answer_lets_nothing_through() {
    let home = home("setopt inc_append_history");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    line(&mut shell, "echo a");
    let daemon = home.daemon().unwrap();
    signal(daemon, SIGSTOP);
    line(&mut shell, "mitool --password Secreto1");
    signal(daemon, SIGCONT);
    line(&mut shell, "echo b");
    assert_eq!(
        saved(&home),
        ["echo a", "mitool --password $NOSH_SECRET_1", "echo b"]
    );
    drop(shell);
    assert_eq!(anywhere(&home, "Secreto1"), None);
}

#[test]
fn a_line_of_several_lines() {
    let home = home("setopt inc_append_history");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("for i in 1; do");
    shell.enter();
    shell.type_text("mitool --password Secreto1");
    shell.enter();
    line(&mut shell, "done");
    line(&mut shell, "echo b");
    let text = std::fs::read_to_string(home.path().join(".zsh_history")).unwrap();
    assert!(text.contains("mitool --password $NOSH_SECRET_1"), "{text}");
    assert!(!text.contains("Secreto1"), "{text}");
}
