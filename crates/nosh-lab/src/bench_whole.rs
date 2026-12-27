//! `nosh-lab bench-day`: a shell like yours with everything on, measured as
//! it feels: how long a new terminal takes, a key, Tab, Enter, and what the daemon
//! costs while nobody types.
//!
//! Beside it, the same shell without nosh, by turns, so that what else the
//! machine is doing counts for both.

use crate::bench::{LENGTHS, PROBE, Times, line, probe, type_keys, wait};
use crate::bench_prompt::every_piece;
use crate::{Home, Shell};
use std::io;
use std::time::{Duration, Instant};

/// What every zsh writes when a line can be typed: the marks of a paste, on.
pub(crate) const READY: &str = "\x1b[?2004h";

const CLASSIC: &str = "mark = \"logo\"\naccent = \"blue\"\n";

/// With an engagement, targets, a log being written and a history to suggest.
pub(crate) fn home(nosh: bool, probes: bool) -> io::Result<Home> {
    let home = Home::like_yours()?;
    home.write(".config/nosh/config.toml", CLASSIC)?;
    for (list, text) in [
        ("common", "admin\n"),
        ("big", "a\n"),
        ("raft-small-words", "b\n"),
    ] {
        home.write(&format!("SecLists/Discovery/Web-Content/{list}.txt"), text)?;
    }
    let history: String = (0..5000)
        .map(|n| {
            format!(
                ": {}:0;echo orden {n} 10.10.11.{}\n",
                1_790_000_000 + n,
                n % 250
            )
        })
        .collect();
    home.write(".zsh_history", &history)?;
    if nosh {
        if probes {
            home.append(".zshrc.local", PROBE)?;
        }
        home.nosh(&[
            "eng",
            "new",
            "olmeca",
            "--scope",
            "10.10.11.0/24",
            "10.10.11.42",
        ])?;
    } else {
        without(&home)?;
    }
    Ok(home)
}

fn without(home: &Home) -> io::Result<()> {
    let local = std::fs::read_to_string(home.path().join(".zshrc.local"))?;
    home.write(
        ".zshrc.local",
        &local.replace("source $NOSH_LAB_PLUGIN\n", ""),
    )
}

/// `all`: with every piece of the prompt.
pub fn run(quick: bool, all: bool) -> io::Result<()> {
    let keys = if quick { 40 } else { 300 };
    let rounds = if quick { 5 } else { 40 };
    let (with, plain) = (home(true, false)?, home(false, false)?);
    let more = if all { every_piece() } else { String::new() };
    let settings = format!("{CLASSIC}{more}");
    with.write(".config/nosh/config.toml", &settings)?;

    println!(
        "Milliseconds.\n\n| a new terminal, until one can type | p50 | p95 | worst |\n|---|---|---|---|"
    );
    let (mut ours, mut bare) = (Times::default(), Times::default());
    for turn in 0..rounds + 2 {
        let one = Shell::first_prompt(&with, READY)?;
        let other = Shell::first_prompt(&plain, READY)?;
        // The first ones warm the disk up.
        if turn >= 2 {
            ours.add(one);
            bare.add(other);
        }
    }
    println!(
        "| with nosh | {} |\n| without | {} |",
        ours.cells(),
        bare.cells()
    );

    println!("\n| a key | letters | p50 | p95 | worst |\n|---|---|---|---|---|");
    let probed = home(true, true)?;
    probed.write(".config/nosh/config.toml", &settings)?;
    let mut shell = Shell::sized(&probed, 50, 160)?;
    let mut other = Shell::sized(&plain, 50, 160)?;
    for length in LENGTHS {
        type_keys(&mut shell, &line(length), 10);
        probe(&mut shell, &probed)?;
        let seen = type_keys(&mut shell, &line(length), keys);
        let [answer, shown, hook] = probe(&mut shell, &probed)?;
        let before = type_keys(&mut other, &line(length), keys / 2);
        for (name, times) in [
            ("what the key waits for nosh", &hook),
            ("the daemon's answer", &answer),
            ("its colors on the screen", &shown),
            ("from the terminal, all of it", &seen),
            ("the same without nosh", &before),
        ] {
            println!("| {name} | {length} | {} |", times.cells());
        }
    }
    drop((shell, other));

    println!("\n| the rest, from the terminal | p50 | p95 | worst |\n|---|---|---|---|");
    let mut shell = Shell::sized(&with, 50, 160)?;
    for (name, text, key) in [
        ("Tab: a flag", "nmap --min-ra", "\t"),
        ("Tab: the flags of ffuf", "ffuf -", "\t"),
        ("Tab: a mode of hashcat by name", "hashcat -m kerbe", "\t"),
        ("Tab: the wordlists", "ffuf -w ", "\t"),
        ("Ctrl+R", "", "\x12"),
        ("Alt+I", "ffuf -w ", "\x1bi"),
    ] {
        let times = after(&mut shell, text, key, rounds)?;
        println!("| {name} | {} |", times.cells());
    }
    let mut other = Shell::sized(&plain, 50, 160)?;
    let (mut ours, mut bare) = (Times::default(), Times::default());
    for _ in 0..keys {
        ours.add(enter(&mut shell));
        bare.add(enter(&mut other));
    }
    println!("| Enter, to the next prompt | {} |", ours.cells());
    println!("| Enter without nosh | {} |", bare.cells());

    println!("\nThe daemon, with five terminals open and nobody typing:");
    let mut more = Vec::new();
    for _ in 0..4 {
        let mut shell = Shell::sized(&with, 50, 160)?;
        shell.type_text("nmap -sV 10.10.11.42");
        more.push(shell);
    }
    shell.settle();
    // The index of files is made some seconds after the first shell.
    std::thread::sleep(Duration::from_secs(if quick { 1 } else { 8 }));
    wait(&with, if quick { 3 } else { 30 });
    Ok(())
}

/// From a key to the last thing drawn because of it.
fn after(shell: &mut Shell, text: &str, key: &str, rounds: usize) -> io::Result<Times> {
    let mut times = Times::default();
    for turn in 0..rounds + 2 {
        shell.send(b"\x07\x15\x0c");
        shell.settle();
        shell.type_text(text);
        shell.settle();
        let start = Instant::now();
        shell.send(key.as_bytes());
        let mut last = start;
        while shell.read(Duration::from_millis(60)) {
            last = Instant::now();
        }
        if turn >= 2 {
            times.add(last - start);
        }
        if key != "\t" {
            shell.send(b"\x1b");
            shell.quiet(Duration::from_millis(60));
        }
    }
    shell.send(b"\x07\x15\x0c");
    shell.settle();
    Ok(times)
}

/// From Enter to the prompt of the next line.
fn enter(shell: &mut Shell) -> Duration {
    shell.type_text(":");
    let from = shell.raw.len();
    let start = Instant::now();
    shell.send(b"\r");
    shell.until(2, |s| {
        String::from_utf8_lossy(&s.raw[from..]).contains(READY)
    });
    let took = start.elapsed();
    shell.quiet(Duration::from_millis(20));
    took
}
