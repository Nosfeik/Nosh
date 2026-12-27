//! How long the prompt takes: from Enter to the new one on the screen, and to
//! the last time it is corrected (git), against powerlevel10k with
//! your own settings.

use crate::bench::{Times, wait};
use crate::bench_start::power;
use crate::{Home, Shell};
use nosh_config::section::piece::PIECES;
use nosh_prompt::piece::Takes;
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

#[derive(Default)]
struct Round {
    shown: Times,
    settled: Times,
}

/// The settings that turn on every piece there is, also with nothing to say and
/// with all that it can say.
#[must_use]
pub fn every_piece() -> String {
    let names: Vec<String> = PIECES.iter().map(|p| format!("{:?}", p.0)).collect();
    let mut text = format!("pieces = [{}]\n", names.join(", "));
    for (name, piece) in PIECES {
        text += &format!("[piece.{name}]\nshow = \"always\"\n");
        for option in nosh_prompt::piece::kind(*piece).options {
            if matches!(option.takes, Takes::Names(names) if names.contains(&"full")) {
                text += &format!("{} = \"full\"\n", option.name);
            }
        }
    }
    text
}

/// A tunnel that goes nowhere, in a network of its own.
const TUNNEL: &str = "ip link add tun0 type dummy && ip addr add 10.10.14.7/23 dev tun0 && ip link set tun0 up && ip route add 10.10.0.0/16 dev tun0; exec unshare --user --map-user=1000 --map-group=1000 \"$@\"";

/// `nosh-lab bench-prompt --all`: the usual pieces beside every piece there
/// is, by turns, with a tunnel, an engagement and a target; and what each piece
/// costs.
pub fn every(quick: bool, extra: &[String]) -> io::Result<()> {
    let rounds = if quick { 5 } else { 50 };
    let folders = Home::empty()?;
    let small = folders.path().join("olmeca/scans");
    std::fs::create_dir_all(&small)?;
    let deep = folders.path().join("una/carpeta/dentro/de-otra/".repeat(8));
    let deep = deep.join("fondo");
    std::fs::create_dir_all(&deep)?;
    let big = folders.path().join("repo-grande");
    repository(&big, 5000)?;
    let mut places = vec![
        ("a small folder".to_owned(), small),
        ("33 folders deep".to_owned(), deep),
        (describe(&big), big),
    ];
    for folder in extra {
        let path = std::fs::canonicalize(folder)?;
        places.push((describe(&path), path));
    }

    println!(
        "Milliseconds from Enter, {} times each, by turns. {}.\n",
        rounds * 4,
        power()
    );
    println!(
        "| pieces | where | on the screen: p50 | p95 | worst | as it stays: p50 | p95 | worst |"
    );
    println!("|---|---|---|---|---|---|---|---|");
    let every = every_piece();
    let mut inside = Vec::new();
    for (place, path) in &places {
        let mut sides = [
            (
                "the usual ones",
                "",
                Round::default(),
                <[Times; 3]>::default(),
            ),
            (
                "every one",
                every.as_str(),
                Round::default(),
                <[Times; 3]>::default(),
            ),
        ];
        for _ in 0..4 {
            for (_, settings, round, probes) in &mut sides {
                let mut home = nosh()?;
                let text = format!("mark = \"logo\"\naccent = \"blue\"\n{settings}\n");
                home.write(".config/nosh/config.toml", &text)?;
                home.append(".zshrc.local", PROBE)?;
                home.inside = ["unshare", "-rn", "sh", "-c", TUNNEL, "sh"]
                    .map(str::to_owned)
                    .to_vec();
                let some = measure(&home, path, rounds, "eng new olmeca 10.10.11.42")?;
                round.shown.join(some.shown);
                round.settled.join(some.settled);
                let text = std::fs::read_to_string(home.path().join("probe")).unwrap_or_default();
                for (line, all) in text.lines().zip(probes.iter_mut()) {
                    all.join(Times::of(line));
                }
            }
        }
        for (name, _, round, probes) in sides {
            let (shown, settled) = (round.shown.cells(), round.settled.cells());
            println!("| {name} | {place} | {shown} | {settled} |");
            inside.push((name, place, probes));
        }
    }
    println!(
        "\n| pieces | where | the daemon's answer: p50 | p95 | worst | all before the prompt: p50 | p95 | worst |"
    );
    println!("|---|---|---|---|---|---|---|---|");
    for (name, place, [wait, all, _]) in &inside {
        println!("| {name} | {place} | {} | {} |", wait.cells(), all.cells());
    }

    let names: Vec<&str> = PIECES.iter().map(|p| p.0).collect();
    let rounds = if quick { 50 } else { 500 };
    for (place, path) in &places {
        let whole = nosh_prompt::measure::answer(path, folders.path(), &names, rounds);
        println!("\nMillionths of a second, in the daemon: {place}.\n");
        println!(
            "| piece | in the answer: p50 | p95 | worst | to find it out: p50 | p95 | worst | |"
        );
        println!("|---|---|---|---|---|---|---|---|");
        println!(
            "| all of it, with every piece | {} | | | | |",
            Times::new(whole).micro()
        );
        let mut prices = nosh_prompt::measure::pieces(path, folders.path(), rounds);
        let middle = |took: &[f64]| {
            let mut took = took.to_vec();
            took.sort_by(f64::total_cmp);
            took.get(took.len() / 2).copied().unwrap_or(0.0)
        };
        prices.sort_by(|a, b| middle(&b.answer).total_cmp(&middle(&a.answer)));
        for price in prices {
            let find = if price.find.is_empty() {
                " | | ".to_owned()
            } else {
                Times::new(price.find).micro()
            };
            println!(
                "| {} | {} | {find} | {} |",
                price.name,
                Times::new(price.answer).micro(),
                if price.apart { "apart" } else { "" }
            );
        }
    }
    println!("\nAt the end: {}.", power());
    Ok(())
}

/// A repository with some files changed and some that are new.
fn repository(folder: &Path, files: usize) -> io::Result<()> {
    for n in 0..files {
        let place = folder.join(format!("src/m{}", n / 50));
        if n % 50 == 0 {
            std::fs::create_dir_all(&place)?;
        }
        std::fs::write(place.join(format!("f{n}.rs")), format!("// {n}\n"))?;
    }
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["add", "."],
        &["commit", "-q", "-m", "one"],
    ] {
        let done = Command::new("git")
            .args(["-c", "user.name=lab", "-c", "user.email=lab@lab"])
            .args(args)
            .current_dir(folder)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null")
            .status()?;
        if !done.success() {
            return Err(io::Error::other("git could not make a repository"));
        }
    }
    std::fs::write(folder.join("src/m0/f0.rs"), "// other\n")?;
    std::fs::write(folder.join("nuevo.txt"), "x\n")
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
            let round = measure(&home, path, rounds, ":")?;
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
    measure(&home, &places[0].1, rounds, ":")?;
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
    // `NOSH_LAB_CONFIG`: more settings, to see what they cost.
    let more = std::env::var("NOSH_LAB_CONFIG").unwrap_or_default();
    home.write(
        ".config/nosh/config.toml",
        &format!("mark = \"logo\"\naccent = \"blue\"\n{more}\n"),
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

/// `first`: what is run before anything else.
fn measure(home: &Home, place: &Path, rounds: usize, first: &str) -> io::Result<Round> {
    let mut shell = Shell::sized(home, 40, 160)?;
    shell.type_text(first);
    shell.send(b"\r");
    shell.quiet(Duration::from_millis(500));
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
