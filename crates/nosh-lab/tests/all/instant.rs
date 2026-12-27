//! `zsh/nosh.instant.zsh`: the prompt that is there before `.zshrc` ends, and
//! how the real one takes its place.

use nosh_lab::{Home, Shell};
use std::collections::BTreeSet;
use std::time::Duration;

const LINE: &str = "source ${NOSH_LAB_PLUGIN:h}/nosh.instant.zsh\n";
/// What zsh writes when a line can be typed.
const READY: &[u8] = b"\x1b[?2004h";

/// A home with the line at the top of its `.zshrc`, `middle` after it and nosh
/// at the end, that has already had a shell.
fn home(settings: &str, middle: &str) -> Option<Home> {
    let mut home = Home::plain().unwrap();
    home.write(".config/nosh/config.toml", settings).unwrap();
    home.set("NOSH_PROMPT", "1");
    home.real(&["sleep", "cat", "stty", "touch", "git", "zsh"])
        .unwrap();
    let zsh = std::process::Command::new("zsh").arg("--version").output();
    if zsh.is_err() || nosh_lab::binary().is_none() {
        return None;
    }
    home.write(".zshrc", "bindkey -e\nsource $NOSH_LAB_PLUGIN\n")
        .unwrap();
    let mut shell = Shell::sized(&home, 24, 80).unwrap();
    shell.until(5, |s| s.text().contains('❯'));
    for _ in 0..2 {
        shell.type_text("true");
        shell.enter();
        shell.quiet(Duration::from_millis(150));
    }
    assert!(home.path().join(".cache/nosh/start").exists());
    drop(shell);
    home.write(
        ".zshrc",
        &format!("{LINE}bindkey -e\n{middle}\nsource $NOSH_LAB_PLUGIN\n"),
    )
    .unwrap();
    Some(home)
}

fn has(shell: &Shell, what: &[u8]) -> bool {
    shell.raw.windows(what.len()).any(|w| w == what)
}

/// From its start to the prompt that can be typed at: every screen there was.
fn start(home: &Home, typed: &[(&str, &str)]) -> (Shell, Vec<Vec<String>>) {
    let (shell, seen, _) = film(home, typed);
    (shell, seen)
}

/// The same, and the rows where the cursor has been since there is a prompt.
fn film(home: &Home, typed: &[(&str, &str)]) -> (Shell, Vec<Vec<String>>, BTreeSet<u16>) {
    let mut shell = Shell::open(home, 24, 80).unwrap();
    let mut seen: Vec<Vec<String>> = Vec::new();
    let mut typed = typed.iter();
    let mut next = typed.next();
    let limit = std::time::Instant::now() + Duration::from_secs(10);
    let mut calm = 0;
    let mut cursor = BTreeSet::new();
    while calm < 60 && std::time::Instant::now() < limit {
        if shell.read(Duration::from_millis(5)) {
            calm = 0;
        } else if has(&shell, READY) && next.is_none() {
            calm += 1;
        }
        let rows: Vec<String> = shell
            .screen()
            .rows(0, 80)
            .map(|r| r.trim_end().to_owned())
            .collect();
        // Between these two marks a terminal shows nothing of what comes.
        let count = |mark: &[u8]| shell.raw.windows(8).filter(|w| *w == mark).count();
        let whole = count(b"\x1b[?2026h") == count(b"\x1b[?2026l");
        if whole && shell.text().contains('❯') {
            cursor.insert(shell.screen().cursor_position().0);
        }
        if whole && seen.last() != Some(&rows) {
            seen.push(rows);
        }
        // Each one when what it waits for is on the screen.
        if let Some((sign, keys)) = next
            && shell.text().contains(sign)
        {
            shell.send(keys.as_bytes());
            next = typed.next();
        }
    }
    (shell, seen, cursor)
}

fn full(rows: &[String]) -> Vec<&str> {
    let last = rows
        .iter()
        .rposition(|r| !r.is_empty())
        .map_or(0, |at| at + 1);
    rows[..last].iter().map(String::as_str).collect()
}

/// The screens, one after another, without the empty rows after the last.
fn frames(seen: &[Vec<String>]) -> Vec<Vec<&str>> {
    seen.iter()
        .map(|rows| full(rows))
        .filter(|rows| !rows.is_empty())
        .collect()
}

#[test]
fn it_is_there_from_the_start_and_nothing_moves() {
    for layout in ["classic", "above", "below", "islands"] {
        let Some(home) = home(&format!("layout = \"{layout}\"\n"), "sleep 0.3") else {
            return;
        };
        let (shell, seen) = start(&home, &[]);
        // Another shell, without the line: the prompt of always.
        home.write(".zshrc", "bindkey -e\nsource $NOSH_LAB_PLUGIN\n")
            .unwrap();
        let (usual, _) = start(&home, &[]);
        // From the first thing on the screen to the last, always the same.
        let frames = frames(&seen);
        assert_eq!(frames.len(), 1, "{layout}: {frames:#?}");
        assert_eq!(shell.rows(), usual.rows(), "{layout}");
        assert_eq!(
            shell.screen().cursor_position(),
            usual.screen().cursor_position()
        );
        // And with its colors.
        let same = shell
            .screen()
            .rows_formatted(0, 80)
            .eq(usual.screen().rows_formatted(0, 80));
        assert!(same, "{layout}");
    }
}

#[test]
fn in_a_light_terminal_it_is_light_all_the_time() {
    let Some(mut home) = home("", "sleep 0.2") else {
        return;
    };
    home.background = Some("rgb:fafa/fafa/fbfb".to_owned());
    // The first one asks, and leaves it said for the next.
    let (mut shell, _) = start(&home, &[]);
    shell.enter();
    shell.quiet(Duration::from_millis(200));
    drop(shell);
    let (shell, _) = start(&home, &[]);
    let raw = String::from_utf8_lossy(&shell.raw).into_owned();
    let dark = "\x1b[38;2;247;94;125m";
    assert!(raw.contains('❯') && !raw.contains(dark), "{raw:?}");
}

#[test]
fn what_is_typed_meanwhile_is_not_lost() {
    let Some(home) = home("", "sleep 0.3") else {
        return;
    };
    let (mut shell, seen) = start(&home, &[("❯", "echo hola")]);
    let row = |rows: &Vec<&str>| rows.last().map_or("", |r| r).to_owned();
    let seen: Vec<String> = frames(&seen).iter().map(row).collect();
    // It is seen while it is typed, and at the end it is not written again.
    let ends = |what: &str| seen.iter().filter(|r| r.ends_with(what)).count();
    assert!(
        ends("❯ echo hola") >= 1 && ends("❯ ec") + ends("❯ echo") == 0,
        "{seen:#?}"
    );
    shell.type_text(" y adios");
    shell.enter();
    assert!(
        shell.text().contains("\nhola y adios\n"),
        "{}",
        shell.text()
    );

    // Before there is anything on the screen.
    let mut shell = Shell::open(&home, 24, 80).unwrap();
    shell.send(b"echo ");
    shell.until(5, |s| s.text().contains('❯'));
    assert_eq!(shell.text().lines().next(), Some(""), "{}", shell.text());
    shell.send(b"antes");
    let end = |s: &Shell| s.rows().last().is_some_and(|r| r.ends_with("❯ echo antes"));
    assert!(shell.until(5, end), "{}", shell.text());

    // With Enter, and with something for the next line and a key that is not a
    // letter.
    let (mut shell, _) = start(&home, &[("❯", "echo uno\recho dox\x7fs")]);
    shell.until(5, |s| {
        s.rows().last().is_some_and(|r| r.ends_with("❯ echo dos"))
    });
    assert_eq!(
        shell.rows(),
        ["❯ echo uno", "uno", "", "\u{f165d}  \u{f015} ~ ❯ echo dos"]
    );
}

#[test]
fn what_zshrc_writes_is_shown_over_it() {
    let middle =
        "print hola; print -u2 aviso; cat <<< de_cat; sleep 0.2; stty -ixon; print -rn sin_final";
    let Some(home) = home("", middle) else {
        return;
    };
    let (mut shell, seen) = start(&home, &[]);
    assert!(frames(&seen)[0][1].ends_with("~ ❯"), "{:#?}", frames(&seen));
    let rows = shell.rows();
    assert_eq!(
        rows[..5],
        ["hola", "aviso", "de_cat", "sin_final", ""],
        "{rows:?}"
    );
    assert!(rows[5].ends_with("~ ❯") && rows.len() == 6, "{rows:?}");
    // The terminal is the shell's again, and `stty` had it all the time.
    assert_eq!(
        crate::peek(&mut shell, "[[ -t 1 && -t 2 ]] && print yes"),
        "yes"
    );
    assert!(crate::peek(&mut shell, "stty -a").contains("-ixon"));
    assert_eq!(
        crate::peek(
            &mut shell,
            "print $+functions[read] $+functions[vared] ${(M)precmd_functions:#_nosh_i*} $options[promptsp]"
        ),
        "0 0 on"
    );
    assert_eq!(crate::peek(&mut shell, "print ~/run/nosh/start.*(N)"), "");
}

#[test]
fn a_question_is_asked() {
    let middle = "print antes; printf '¿Sigo? '; read -k 1 -s answer; print; print \"dijo $answer\"; sleep 0.1";
    let Some(home) = home("", middle) else {
        return;
    };
    let mut shell = Shell::open(&home, 24, 80).unwrap();
    shell.until(5, |s| s.text().contains("¿Sigo?"));
    // zsh shows it a moment before it stops the terminal from writing keys.
    shell.quiet(Duration::from_millis(60));
    shell.send(b"s");
    shell.until(5, |s| has(s, READY));
    shell.quiet(Duration::from_millis(100));
    let rows = shell.rows();
    assert_eq!(rows[..4], ["antes", "¿Sigo?", "dijo s", ""], "{rows:?}");
    assert!(rows[4].ends_with("~ ❯") && rows.len() == 5, "{rows:?}");
}

#[test]
fn a_zshrc_that_does_not_end() {
    // Ctrl+C, before nosh.
    let Some(home) = home("", "print hola; touch ~/here; sleep 5; print never") else {
        return;
    };
    let zshrc = std::fs::read_to_string(home.path().join(".zshrc")).unwrap();
    home.write(".zshrc", &zshrc.replacen('\n', "\nPS1='plain> '\n", 1))
        .unwrap();
    let mut shell = Shell::open(&home, 24, 80).unwrap();
    shell.until(5, |_| home.path().join("here").exists());
    shell.send(b"\x03");
    shell.until(5, |s| has(s, READY));
    shell.quiet(Duration::from_millis(100));
    assert_eq!(shell.rows(), ["hola", "plain>"], "{}", shell.text());
    assert_eq!(crate::peek(&mut shell, "print here"), "here");
    // One that becomes something else, which does not have the terminal: the
    // next ones start as without the line.
    home.write(".zshrc", &format!("{LINE}sleep 0.1\nexec sleep 0.2\n"))
        .unwrap();
    for there in [true, false] {
        let mut shell = Shell::open(&home, 24, 80).unwrap();
        assert_eq!(shell.until(1, |s| s.text().contains('❯')), there);
        std::thread::sleep(Duration::from_millis(400));
    }
    // Later than what was left, to the thousandth.
    std::thread::sleep(Duration::from_millis(20));
    home.write(".zshrc", &zshrc.replace("sleep 5", "sleep 0.2"))
        .unwrap();
    // It was changed: it is tried again.
    let (_, seen) = start(&home, &[]);
    assert!(frames(&seen)[0][1].ends_with("❯"), "{:#?}", frames(&seen));
}

#[test]
fn without_a_daemon_it_does_not_wait() {
    let Some(home) = home("", "sleep 0.3") else {
        return;
    };
    home.nosh(&["quit"]).unwrap();
    let (mut shell, seen) = start(&home, &[]);
    assert!(frames(&seen)[0][1].ends_with("~ ❯"), "{:#?}", frames(&seen));
    shell.until(5, |s| s.text().contains('❯'));
    assert_eq!(shell.rows().len(), 2, "{:?}", shell.rows());
    // And with one that is there and does not answer.
    let pid = home.daemon().unwrap();
    drop(shell);
    nosh_lab::signal(pid, nosh_lab::SIGSTOP);
    let before = std::time::Instant::now();
    let mut shell = Shell::open(&home, 24, 80).unwrap();
    shell.until(2, |s| s.text().contains('❯'));
    let took = before.elapsed();
    nosh_lab::signal(pid, nosh_lab::SIGCONT);
    assert!(took < Duration::from_millis(200), "{took:?}");
}

#[test]
fn a_terminal_that_changes_its_size() {
    let Some(home) = home("layout = \"classic\"\n", "sleep 0.4") else {
        return;
    };
    for columns in [50, 120] {
        let mut shell = Shell::open(&home, 24, 80).unwrap();
        shell.until(2, |s| s.text().contains('❯'));
        shell.resize(20, columns);
        shell.until(5, |s| has(s, READY));
        shell.quiet(Duration::from_millis(100));
        assert_eq!(shell.rows().len(), 2, "{:?}", shell.rows());
        assert_eq!(shell.text().matches('❯').count(), 1, "{}", shell.text());
    }
}

#[test]
fn at_the_bottom_of_a_screen_that_is_full() {
    let Some(home) = home("", "sleep 0.2") else {
        return;
    };
    let mut shell = Shell::sized(&home, 24, 80).unwrap();
    shell.until(5, |s| has(s, READY));
    shell.type_text("for n in {1..40}; do print line$n; done; exec zsh -i");
    let from = shell.raw.len();
    shell.send(b"\r");
    shell.until(5, |s| {
        s.raw[from..].windows(READY.len()).any(|w| w == READY)
    });
    shell.quiet(Duration::from_millis(150));
    let text = shell.text();
    assert!(text.contains("line40\n\n\u{f165d}"), "{text}");
    assert_eq!(text.matches("~ ❯").count(), 1, "{text}");
}

/// Your home, with powerlevel10k's instant prompt written by a shell that uses
/// it, and nosh's line before or after its own.
fn with_theirs(ours_first: bool) -> Option<Home> {
    let mut home = Home::like_yours().unwrap();
    home.set("NOSH_PIECES", "result,dir,git,vpn,target");
    let zshrc = std::fs::read_to_string(home.path().join(".zshrc")).unwrap_or_default();
    if !home.path().join(".powerlevel10k").is_dir() || !zshrc.contains("powerlevel10k") {
        return None;
    }
    let theirs = "if [[ -r ~/.cache/p10k-instant-prompt-${(%):-%n}.zsh ]]; then\n  source ~/.cache/p10k-instant-prompt-${(%):-%n}.zsh\nfi\n";
    let local = std::fs::read_to_string(home.path().join(".zshrc.local")).unwrap();
    // Yours may have it off.
    home.append(
        ".p10k.zsh",
        "\ntypeset -g POWERLEVEL9K_INSTANT_PROMPT=verbose\n",
    )
    .unwrap();
    // One with powerlevel10k, and one with nosh: each leaves its own, and takes
    // the other's away.
    let mut left = Vec::new();
    for off in ["NOSH_PROMPT=0\n", ""] {
        home.write(".zshrc", &format!("{theirs}{zshrc}")).unwrap();
        home.write(".zshrc.local", &format!("{off}{local}"))
            .unwrap();
        let mut shell = Shell::sized(&home, 24, 80).unwrap();
        shell.quiet(Duration::from_millis(300));
        for _ in 0..2 {
            shell.type_text("true");
            shell.enter();
            shell.quiet(Duration::from_millis(400));
        }
        drop(shell);
        let ours = home.path().join(".cache/nosh/start").exists();
        assert_eq!(ours, off.is_empty());
        if off.is_empty() {
            continue;
        }
        // Its script, and the drawings it takes from.
        let cache = home.path().join(".cache");
        let mut folders = vec![cache.clone()];
        while let Some(folder) = folders.pop() {
            for file in std::fs::read_dir(folder).unwrap().flatten() {
                let name = file
                    .path()
                    .strip_prefix(&cache)
                    .unwrap()
                    .display()
                    .to_string();
                if !name.starts_with("p10k-") || name.ends_with(".zwc") {
                    continue;
                }
                match std::fs::read_to_string(file.path()) {
                    Ok(text) => left.push((name, text)),
                    Err(_) => folders.push(file.path()),
                }
            }
        }
    }
    let script = |(name, _): &(String, String)| name.starts_with("p10k-instant");
    assert!(
        left.iter().any(script),
        "it was meant to be there: {left:?}"
    );
    for (name, text) in &left {
        home.write(&format!(".cache/{name}"), text).unwrap();
    }
    let first = if ours_first {
        format!("{LINE}{theirs}")
    } else {
        format!("{theirs}{LINE}")
    };
    home.write(".zshrc", &format!("{first}{zshrc}")).unwrap();
    Some(home)
}

#[test]
fn beside_the_one_of_powerlevel10k() {
    for ours_first in [true, false] {
        let Some(home) = with_theirs(ours_first) else {
            return;
        };
        let (mut shell, seen, cursor) = film(&home, &[("❯", "echo hola")]);
        let frames = frames(&seen);
        let written = frames
            .iter()
            .filter(|r| r.concat().ends_with("❯ echo"))
            .count();
        assert_eq!(written, 0, "{frames:#?}");
        // One prompt, never two, and at the end it is nosh's.
        let prompts = |rows: &Vec<&str>| rows.iter().filter(|r| r.contains('❯')).count();
        assert!(frames.iter().all(|rows| prompts(rows) <= 1), "{frames:#?}");
        assert!(!frames.concat().concat().contains('%'), "{frames:#?}");
        let rows = shell.rows();
        assert_eq!(rows.len(), 2, "{rows:?}");
        assert!(
            rows[1].starts_with('\u{f165d}') || rows[1].starts_with('\u{f303}'),
            "{rows:?}"
        );
        assert!(rows[1].ends_with("~ ❯ echo hola"), "{rows:?}");
        if ours_first {
            // It is the only one that is ever seen, and it does not move.
            assert_eq!(cursor.len(), 1, "{cursor:?}");
            let first = &rows[1][..4];
            assert!(
                frames.iter().all(|r| r[1].starts_with(first)),
                "{frames:#?}"
            );
        }
        shell.enter();
        assert!(shell.text().contains("\nhola\n"), "{}", shell.text());
        assert!(!shell.text().contains("instant prompt"), "{}", shell.text());
        let hooks = crate::peek(&mut shell, "print $precmd_functions");
        assert!(
            !hooks.contains("p9k") && !hooks.contains("_nosh_i"),
            "{hooks}"
        );
    }
}

#[test]
fn in_tmux() {
    let Some(mut home) = home("", "print hola; sleep 0.3") else {
        return;
    };
    if !std::path::Path::new("/usr/bin/tmux").exists() {
        return;
    }
    home.write(
        "tmux.conf",
        "set -g status off\nset -g destroy-unattached on\n",
    )
    .unwrap();
    let (conf, socket) = (home.path().join("tmux.conf"), home.path().join("run/tmux"));
    let (conf, socket) = (conf.to_string_lossy(), socket.to_string_lossy());
    home.inside = ["tmux", "-f", &conf, "-S", &socket, "new-session"]
        .map(str::to_owned)
        .to_vec();
    let mut shell = Shell::open(&home, 24, 80).unwrap();
    assert!(shell.until(5, |s| s.text().contains('❯')));
    assert!(!shell.text().contains("hola"), "{}", shell.text());
    shell.send(b"echo dos");
    assert!(
        shell.until(5, |s| s.text().contains("hola")),
        "{}",
        shell.text()
    );
    shell.quiet(Duration::from_millis(200));
    let rows = shell.rows();
    assert_eq!(rows[..2], ["hola", ""], "{rows:?}");
    assert!(
        rows[2].ends_with("~ ❯ echo dos") && rows.len() == 3,
        "{rows:?}"
    );
    shell.type_text("; exit");
    shell.enter();
}
