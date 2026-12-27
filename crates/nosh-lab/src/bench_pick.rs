//! How long the pickers take, seen from the terminal: from the key that opens
//! one to its first frame, and from each key in it to the last thing it draws.
//!
//! The index is the one of this machine, made in the temporary home: names
//! only, and nothing is written outside of it.

use crate::{Home, Shell};
use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

const GHOST: &[u8] = "\u{f165d}".as_bytes();

struct Times(Vec<f64>);

impl Times {
    fn row(&self, name: &str) {
        let mut sorted = self.0.clone();
        sorted.sort_by(f64::total_cmp);
        let at = |share: f64| {
            let place = ((sorted.len() as f64 - 1.0) * share).round() as usize;
            sorted.get(place).copied().unwrap_or(f64::NAN)
        };
        println!(
            "| {name} | {:.1} | {:.1} | {:.1} |",
            at(0.5),
            at(0.95),
            at(1.0)
        );
    }
}

fn millis(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

/// Presses and waits until something new is in what the terminal received.
fn until(shell: &mut Shell, keys: &[u8], sign: &[u8]) -> f64 {
    let before = shell.raw.len();
    let start = Instant::now();
    shell.send(keys);
    let limit = Duration::from_secs(10);
    while !shell.raw[before..].windows(sign.len()).any(|w| w == sign) && start.elapsed() < limit {
        shell.read(Duration::from_millis(5));
    }
    millis(start)
}

/// Types a text and times each key, until nothing more is drawn.
fn type_in(shell: &mut Shell, text: &str, times: &mut Times) {
    for key in text.chars() {
        let start = Instant::now();
        shell.send(key.to_string().as_bytes());
        let mut last = start;
        while shell.read(Duration::from_millis(if last == start { 500 } else { 250 })) {
            last = Instant::now();
        }
        times.0.push((last - start).as_secs_f64() * 1000.0);
    }
}

pub fn run(rounds: usize) -> io::Result<()> {
    let mut home = Home::plain()?;
    home.write(
        ".zshrc",
        "PS1='> '\nHISTFILE=~/.zsh_history HISTSIZE=100000 SAVEHIST=100000\nsetopt share_history\nsource $NOSH_LAB_PLUGIN\n",
    )?;
    let lines: String = (0..100_000)
        .map(|n| {
            format!(
                ": {}:0;nmap -p {} 10.10.{}.{} -oA scans/{n}\n",
                1_700_000_000 + n,
                n % 65535,
                n % 250,
                n % 254
            )
        })
        .collect();
    home.write(".zsh_history", &lines)?;
    let real = std::env::var("HOME").unwrap_or_default();
    let skip = [
        ".cargo/registry",
        ".cargo/git",
        ".gradle/caches",
        ".local/share/Trash",
        "go/pkg/mod",
    ];
    let skip: Vec<String> = skip.iter().map(|s| format!("{real}/{s}")).collect();
    // Something for the wordlists to show.
    for n in 0..6000 {
        home.write(
            &format!("SecLists/Discovery/{}/list-{n}.txt", n % 40),
            "a\nb\n",
        )?;
    }
    home.set("NOSH_LOCATE_ROOTS", "/")
        .set("NOSH_LOCATE_SKIP", &skip.join(":"));

    println!("| index of this machine | ms |\n|---|---|");
    let start = Instant::now();
    home.nosh(&["locate", "--refresh"])?;
    println!("| made, up to 8 threads | {:.0} |", millis(start));
    let file = home.nosh(&["locate", "--status"])?;
    for name in ["looked at again", "looked at again, once more"] {
        let start = Instant::now();
        home.nosh(&["locate", "--refresh"])?;
        println!("| {name} | {:.0} |", millis(start));
    }
    let start = Instant::now();
    home.nosh(&["locate", "--refresh", "--quiet"])?;
    println!(
        "| looked at again as the daemon does | {:.0} |",
        millis(start)
    );
    let path = file
        .lines()
        .find_map(|l| l.strip_prefix("path "))
        .unwrap_or_default();
    std::fs::remove_file(Path::new(path))?;
    let start = Instant::now();
    home.nosh(&["locate", "--refresh", "--quiet"])?;
    println!("| made as the daemon does | {:.0} |", millis(start));
    for words in [&["passwd"][..], &["nosh", "lib.rs"], &["e"]] {
        let start = Instant::now();
        let found = home.nosh(&[&["locate"], words].concat())?;
        println!(
            "| `nosh locate {}`: {} lines | {:.1} |",
            words.join(" "),
            found.lines().count(),
            millis(start)
        );
    }
    println!("\n{}", file.lines().skip(1).collect::<Vec<_>>().join(", "));

    println!("\n| from the terminal, ms | p50 | p95 | worst |\n|---|---|---|---|");
    let mut shell = Shell::sized(&home, 40, 150)?;
    shell.quiet(Duration::from_millis(400));
    let frame = b"\x1b[?2026l";
    for (name, key) in [
        ("files", "\x14"),
        ("history of 100,000", "\x12"),
        ("wordlists", "\x1bi"),
        ("folders", "\x1bc"),
    ] {
        let mut first = Times(Vec::new());
        let mut list = Times(Vec::new());
        for round in 0..rounds * 2 {
            // The ghost is on the first line of the list.
            let sign = if round % 2 == 0 { frame } else { GHOST };
            let took = until(&mut shell, key.as_bytes(), sign);
            if round % 2 == 0 {
                &mut first
            } else {
                &mut list
            }
            .0
            .push(took);
            shell.quiet(Duration::from_millis(80));
            shell.send(b"\x1b");
            shell.quiet(Duration::from_millis(80));
        }
        first.row(&format!("{name}: first frame"));
        list.row(&format!("{name}: the list in it"));
    }
    for (name, key, words) in [
        (
            "files",
            "\x14",
            &["rockyou", "nosh lib rs", "etc/hosts", "readme md"][..],
        ),
        (
            "history of 100,000",
            "\x12",
            &["10.250 77", "nmap 443", "scans/99"],
        ),
    ] {
        let mut times = Times(Vec::new());
        for text in words
            .iter()
            .cycle()
            .take(words.len() * (rounds / 10).max(1))
        {
            shell.send(key.as_bytes());
            shell.quiet(Duration::from_millis(700));
            type_in(&mut shell, text, &mut times);
            shell.send(b"\x1b");
            shell.quiet(Duration::from_millis(80));
        }
        times.row(&format!("{name}: each key"));
    }

    // A million lines through a pipe.
    home.write(
        "million",
        &(0..1_000_000u32)
            .map(|n| {
                format!(
                    "Discovery/{:x}/raft-{}-list-{n}.txt\n",
                    n.wrapping_mul(2_654_435_761),
                    n % 977
                )
            })
            .collect::<String>(),
    )?;
    shell.type_text("$NOSH_BIN pick < million");
    let start = Instant::now();
    let first = until(&mut shell, b"\r", frame);
    shell.until(20, |s| {
        s.text().contains("/1,000,000") && !s.text().contains("1,000,000…")
    });
    let all = millis(start);
    shell.quiet(Duration::from_millis(200));
    if let Some(pid) = picker(&home) {
        println!(
            "| 1,000,000 lines: memory, MB | {:.0} | | |",
            anonymous(pid) / 1024.0
        );
    }
    println!("| 1,000,000 lines: first frame | {first:.1} | | |");
    println!("| 1,000,000 lines: all of them there | {all:.0} | | |");
    let mut times = Times(Vec::new());
    for text in ["raft 77 9f", "disc 12 txt", "list-5 !33"] {
        type_in(&mut shell, text, &mut times);
        shell.send(b"\x15");
        shell.quiet(Duration::from_millis(100));
    }
    times.row("1,000,000 lines: each key");
    // While they are still coming.
    shell.send(b"\x1b");
    shell.quiet(Duration::from_millis(150));
    shell.type_text("$NOSH_BIN pick < million");
    until(&mut shell, b"\r", frame);
    let start = Instant::now();
    shell.send(b"r");
    shell.until(5, |s| {
        s.text().lines().any(|l| l.trim_start().starts_with("❯  r"))
    });
    println!(
        "| 1,000,000 lines: a key while they come in | {:.1} | | |",
        millis(start)
    );
    shell.send(b"\x1b");
    shell.quiet(Duration::from_millis(100));

    // At rest, open.
    shell.send(b"\x14");
    shell.quiet(Duration::from_millis(700));
    if let Some(pid) = picker(&home) {
        let ticks = || {
            let tasks = std::fs::read_dir(format!("/proc/{pid}/task"))
                .into_iter()
                .flatten()
                .flatten();
            tasks
                .filter_map(|t| std::fs::read_to_string(t.path().join("schedstat")).ok())
                .filter_map(|s| s.split(' ').next()?.parse::<u64>().ok())
                .sum::<u64>()
        };
        let before = ticks();
        std::thread::sleep(Duration::from_secs(5));
        println!(
            "\nopen and at rest: {:.2} ms of CPU in 5 s",
            ticks().saturating_sub(before) as f64 / 1e6
        );
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        for line in status
            .lines()
            .filter(|l| l.starts_with("Rss") || l.starts_with("VmRSS"))
        {
            println!("  {}", line.replace('\t', " "));
        }
    }
    if let Some(pid) = home.daemon() {
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        let memory = status
            .lines()
            .find(|l| l.starts_with("VmRSS"))
            .unwrap_or_default();
        println!("daemon: {}", memory.replace('\t', " "));
    }
    Ok(())
}

/// The memory of a process that is its own, in KiB.
fn anonymous(pid: i32) -> f64 {
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let line = status.lines().find_map(|l| l.strip_prefix("RssAnon:"));
    let number = line.and_then(|l| l.split_whitespace().next());
    number.and_then(|n| n.parse().ok()).unwrap_or(f64::NAN)
}

/// The picker that is open in a home.
fn picker(home: &Home) -> Option<i32> {
    std::fs::read_dir("/proc").ok()?.flatten().find_map(|p| {
        let line = std::fs::read(p.path().join("cmdline")).ok()?;
        let line = String::from_utf8_lossy(&line).into_owned();
        let cwd = std::fs::read_link(p.path().join("cwd")).ok()?;
        let ours = line.contains("\0pick\0") && cwd.starts_with(home.path());
        ours.then(|| p.file_name().to_string_lossy().parse().ok())?
    })
}
