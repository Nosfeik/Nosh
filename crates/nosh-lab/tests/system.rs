//! What zsh has to tell for the pieces of the shell: the codes of a pipeline,
//! the keymap in force and the jobs. Skipped where there is no zsh or no
//! binary built.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use nosh_lab::{Home, Shell};
use std::process::Command;
use std::time::Duration;

fn start(settings: &str, zshrc: &str) -> Option<(Home, Shell)> {
    let mut home = Home::plain().unwrap();
    home.write(".config/nosh/config.toml", settings).unwrap();
    let plugin = "source $NOSH_LAB_PLUGIN\n";
    home.write(".zshrc", &format!("{zshrc}\n{plugin}")).unwrap();
    home.set("NOSH_PROMPT", "1");
    home.real(&["sleep"]).unwrap();
    let zsh = Command::new("zsh").arg("--version").output().is_ok();
    if !zsh || nosh_lab::binary().is_none() {
        eprintln!("skipped: no zsh, or nothing was built");
        return None;
    }
    let mut shell = Shell::sized(&home, 24, 80).unwrap();
    shell.until(5, |s| s.rows().concat().contains('~'));
    shell.quiet(Duration::from_millis(300));
    Some((home, shell))
}

/// The last row ends with a text; with nothing, there is only the left side.
#[track_caller]
fn ends(shell: &mut Shell, text: &str) {
    let last = |s: &Shell| s.rows().pop().unwrap_or_default();
    let there = shell.until(5, |s| last(s).trim_end().ends_with(text));
    assert!(there, "{text:?}: {:?}", shell.rows());
}

#[test]
fn the_codes_of_a_pipeline() {
    let settings = "pieces = [\"dir\", \"result\"]\n[piece.result]\npipe = true\n";
    let Some((_home, mut shell)) = start(settings, "bindkey -e\nr() { return $1 }") else {
        return;
    };
    for (command, said) in [
        ("r 1 | true", "1|0"),
        ("r 2 | true | r 3", "× 2|0|3"),
        ("r 4", "× 4"),
        ("true | true", "❯"),
        ("r 1 | true", "1|0"),
        // An empty line has no result, whatever was before it.
        ("", "❯"),
    ] {
        shell.type_text(command);
        shell.enter();
        ends(&mut shell, said);
    }
}

#[test]
fn the_mode_of_vi() {
    let settings = "pieces = [\"dir\", \"vi\"]\n";
    let Some((_home, mut shell)) = start(settings, "bindkey -v\nKEYTIMEOUT=1") else {
        return;
    };
    shell.type_text("echo hi");
    ends(&mut shell, "echo hi");
    for (keys, said) in [
        (&b"\x1b"[..], "NORMAL"),
        (b"v", "VISUAL"),
        (b"\x1b", "NORMAL"),
        (b"R", "REPLACE"),
        (b"\x1b", "NORMAL"),
        (b"A", "echo hi"),
        (b"\x1b", "NORMAL"),
        // The next line starts writing.
        (b"\r", "❯"),
    ] {
        shell.send(keys);
        ends(&mut shell, said);
    }
}

#[test]
fn the_jobs() {
    let settings = "pieces = [\"dir\", \"jobs\"]\nmark = \"ghost\"\n";
    let Some((_home, mut shell)) = start(settings, "bindkey -e") else {
        return;
    };
    for (command, said) in [
        ("sleep 60 &", "\u{f013} 1"),
        ("sleep 60 &", "\u{f013} 2"),
        ("kill %1 %2; sleep 0.2", "❯"),
    ] {
        shell.type_text(command);
        shell.enter();
        ends(&mut shell, said);
    }
}
