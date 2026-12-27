//! How long the prompt takes: from Enter to the new one on the screen, and to
//! the last time it is corrected (git), against powerlevel10k with
//! your own settings.

use crate::bench::{Times, wait};
use crate::{Home, Shell};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

/// How each part looks from inside the shell.
const PROBE: &str = r#"
typeset -ga _probe_wait _probe_all _probe_key
functions -c _nosh_p_prepare _probe_prepare
_nosh_p_prepare() {
  local -F now=$EPOCHREALTIME
  _probe_prepare "$@"
  _probe_all+=( $(( (EPOCHREALTIME - now) * 1e6 )) )
}
functions -c _nosh_call _probe_call
_nosh_call() {
  local -F now=$EPOCHREALTIME
  _probe_call "$@"
  local code=$?
  [[ $2 == prompt ]] && _probe_wait+=( $(( (EPOCHREALTIME - now) * 1e6 )) )
  return $code
}
functions -c _nosh_p_redraw _probe_redraw
_nosh_p_redraw() {
  local -F now=$EPOCHREALTIME
  _probe_redraw "$@"
  _probe_key+=( $(( (EPOCHREALTIME - now) * 1e6 )) )
}
_probe_tell() { print -l "wait $_probe_wait" "all $_probe_all" "key $_probe_key" > ~/probe }
"#;

struct Round {
    shown: Times,
    settled: Times,
}

/// `extra`: folders to be in, besides the usual ones.
pub fn run(quick: bool, extra: &[String]) -> io::Result<()> {
    let rounds = if quick { 20 } else { 200 };
    let small = Home::empty()?;
    std::fs::create_dir_all(small.path().join("olmeca/scans"))?;
    let mut places: Vec<(String, PathBuf)> = vec![(
        "a small folder".to_owned(),
        small.path().join("olmeca/scans"),
    )];
    for folder in extra {
        let path = std::fs::canonicalize(folder)?;
        places.push((describe(&path), path));
    }

    println!("Milliseconds from Enter, {rounds} times each.\n");
    println!("| | where | on the screen: p50 | p95 | worst | as it stays: p50 | p95 | worst |");
    println!("|---|---|---|---|---|---|---|---|");
    let plain = p10k()?;
    plain.append(
        ".zshrc.local",
        "prompt_powerlevel9k_teardown; PS1='%~ ❯ '\n",
    )?;
    for (name, home) in [
        ("nosh", nosh()?),
        ("powerlevel10k", p10k()?),
        ("only `%~ ❯`", plain),
    ] {
        for (place, path) in &places {
            let round = measure(&home, path, rounds)?;
            println!(
                "| {name} | {place} | {} | {} |",
                round.shown.cells(),
                round.settled.cells()
            );
        }
    }

    println!("\n| nosh, from inside | p50 | p95 | worst |\n|---|---|---|---|");
    let home = nosh()?;
    home.append(".zshrc.local", PROBE)?;
    measure(&home, &places[0].1, rounds)?;
    let text = std::fs::read_to_string(home.path().join("probe")).unwrap_or_default();
    for (line, name) in text.lines().zip([
        "the daemon's answer",
        "everything before the prompt",
        "a key, for the right side to yield",
    ]) {
        println!("| {name} | {} |", Times::of(line).cells());
    }

    println!("\n| a new shell, to its first prompt | p50 | p95 | worst |\n|---|---|---|---|");
    let bare = Home::empty()?;
    bare.write(".zshrc", "PS1='~ ❯ '\n")?;
    let off = p10k()?;
    for (name, home) in [
        ("your .zshrc with nosh", &nosh()?),
        ("your .zshrc with powerlevel10k", &off),
        ("zsh with nothing", &bare),
    ] {
        let mut times = Times::default();
        for _ in 0..if quick { 5 } else { 30 } {
            times.add(Shell::first_prompt(home, "❯")?);
        }
        println!("| {name} | {} |", times.cells());
    }
    rest(if quick { 3 } else { 30 }, &places)
}

fn describe(path: &Path) -> String {
    let files = Command::new("git")
        .args(["-C", &path.to_string_lossy(), "ls-files"])
        .output()
        .map_or(0, |o| o.stdout.iter().filter(|b| **b == b'\n').count());
    format!("a repository of {files} files")
}

/// Your setup with nosh's prompt, and with powerlevel10k's and no nosh.
fn nosh() -> io::Result<Home> {
    let home = Home::like_yours()?;
    home.write(
        ".config/nosh/config.toml",
        "mark = \"logo\"\naccent = \"blue\"\n",
    )?;
    Ok(home)
}

fn p10k() -> io::Result<Home> {
    let home = Home::like_yours()?;
    let local = std::fs::read_to_string(home.path().join(".zshrc.local"))?;
    home.write(
        ".zshrc.local",
        &local.replace("source $NOSH_LAB_PLUGIN\n", ""),
    )?;
    Ok(home)
}

fn measure(home: &Home, place: &Path, rounds: usize) -> io::Result<Round> {
    let mut shell = Shell::sized(home, 40, 120)?;
    let name = place
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    shell.type_text(&format!("cd {}", place.display()));
    shell.send(b"\r");
    shell.quiet(Duration::from_millis(1500));
    let mut round = Round {
        shown: Times::default(),
        settled: Times::default(),
    };
    for turn in 0..rounds + 5 {
        shell.type_text(":");
        let before = shell.raw.len();
        let start = Instant::now();
        shell.send(b"\r");
        let (mut shown, mut last) = (None, start);
        while shell.read(if shown.is_none() {
            Duration::from_secs(2)
        } else {
            Duration::from_millis(80)
        }) {
            last = Instant::now();
            if shown.is_none() {
                let new = String::from_utf8_lossy(&shell.raw[before..]);
                // What is past does not say the folder.
                let there = new.split_once(&*name).is_some_and(|(_, r)| r.contains('❯'));
                shown = there.then_some(last);
            }
        }
        // The first ones warm everything up.
        if turn >= 5 {
            round.shown.add(shown.unwrap_or(last) - start);
            round.settled.add(last - start);
        }
    }
    shell.run("(( $+functions[_probe_tell] )) && _probe_tell");
    Ok(round)
}

/// What the daemon costs with five prompts on the screen and nobody typing.
fn rest(seconds: u64, places: &[(String, PathBuf)]) -> io::Result<()> {
    let home = nosh()?;
    let mut shells = Vec::new();
    for turn in 0..5 {
        let mut shell = Shell::sized(&home, 40, 120)?;
        let place = &places[turn % places.len()].1;
        shell.run(&format!("cd {}; TARGET=10.10.11.42", place.display()));
        shell.quiet(Duration::from_millis(300));
        shells.push(shell);
    }
    println!("\nThe daemon, with five shells in those places:");
    wait(&home, seconds);
    Ok(())
}
