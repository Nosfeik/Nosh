//! `nosh-lab bench-start`: how long a new terminal takes to show a prompt, and
//! to take what is typed, in a home like yours: with nosh.instant.zsh, without
//! it, and as it was before nosh. By turns, so that what else the machine is
//! doing counts for all.

use crate::bench::Times;
use crate::bench_whole::{READY, home};
use crate::{Home, Shell};
use std::io;
use std::os::fd::AsRawFd;
use std::path::Path;
use std::time::{Duration, Instant};

const LINE: &str = "source ${NOSH_LAB_PLUGIN:h}/nosh.instant.zsh\n";

/// Whether it runs on the mains, and the profile of the processor.
#[must_use]
pub fn power() -> String {
    let supplies = std::fs::read_dir("/sys/class/power_supply");
    let read = |path: &Path| std::fs::read_to_string(path).unwrap_or_default();
    let mains = supplies.into_iter().flatten().flatten().any(|s| {
        read(&s.path().join("type")).trim() == "Mains"
            && read(&s.path().join("online")).trim() == "1"
    });
    let profile = read(Path::new("/sys/firmware/acpi/platform_profile"));
    let load = read(Path::new("/proc/loadavg"));
    format!(
        "{}, profile `{}`, load {}",
        if mains { "mains" } else { "battery" },
        profile.trim(),
        load.split(' ').next().unwrap_or_default()
    )
}

struct Side {
    name: &'static str,
    home: Home,
    shown: Times,
    ready: Times,
}

/// `rounds` new terminals for each.
pub fn run(rounds: usize) -> io::Result<()> {
    let line = home(true, false)?;
    let zshrc = std::fs::read_to_string(line.path().join(".zshrc"))?;
    line.write(".zshrc", &format!("{LINE}{zshrc}"))?;
    let sides = [
        ("nosh, from the first moment", line),
        ("nosh, without the line", home(true, false)?),
        ("without nosh", home(false, false)?),
    ];
    let mut sides = sides.map(|(name, home)| Side {
        name,
        home,
        shown: Times::default(),
        ready: Times::default(),
    });
    println!(
        "Milliseconds, {rounds} new terminals each, by turns. {}.",
        power()
    );
    // What the first shells leave: the dump of compinit, the word for the next.
    for side in &sides {
        let mut shell = Shell::sized(&side.home, 40, 120)?;
        for _ in 0..2 {
            shell.type_text(":");
            shell.enter();
            shell.quiet(Duration::from_millis(300));
        }
    }
    for cold in [false, true] {
        println!(
            "\n| {} | first prompt: p50 | p95 | worst | typing is taken: p50 | p95 | worst |\n|---|---|---|---|---|---|---|",
            if cold {
                "no daemon, files out of memory"
            } else {
                "warm"
            }
        );
        for turn in 0..rounds + 1 {
            for side in &mut sides {
                if cold {
                    side.home.nosh(&["quit"])?;
                    forget(side.home.path());
                    forget(&crate::repo().join("zsh"));
                    forget(Path::new("/usr/share/zsh"));
                    if let Some(binary) = crate::binary() {
                        forget(&binary);
                    }
                }
                let (shown, ready) = open(&side.home)?;
                if turn > 0 {
                    side.shown.add(shown);
                    side.ready.add(ready);
                }
            }
        }
        for side in &mut sides {
            println!(
                "| {} | {} | {} |",
                side.name,
                std::mem::take(&mut side.shown).cells(),
                std::mem::take(&mut side.ready).cells()
            );
        }
    }
    println!("\nAt the end: {}.", power());
    Ok(())
}

/// A new terminal: until there is a prompt on it, and until zsh reads keys.
fn open(home: &Home) -> io::Result<(Duration, Duration)> {
    let start = Instant::now();
    let mut shell = Shell::open(home, 40, 120)?;
    let has = |s: &Shell, text: &str| {
        s.raw
            .windows(text.len())
            .any(|bytes| bytes == text.as_bytes())
    };
    shell.until(20, |s| has(s, "❯"));
    let shown = start.elapsed();
    shell.until(20, |s| has(s, READY));
    let ready = start.elapsed();
    shell.quiet(Duration::from_millis(60));
    Ok((shown, ready))
}

/// Takes the files of a folder out of the memory of the system, as after a
/// start of the machine. Those that a program has in use stay.
fn forget(path: &Path) {
    let Ok(about) = std::fs::symlink_metadata(path) else {
        return;
    };
    if about.is_dir() {
        for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
            forget(&entry.path());
        }
    } else if about.is_file()
        && let Ok(file) = std::fs::File::open(path)
    {
        let _ = file.sync_data();
        // SAFETY: advice about a descriptor that is open.
        unsafe {
            libc::posix_fadvise(file.as_raw_fd(), 0, 0, libc::POSIX_FADV_DONTNEED);
        }
    }
}
