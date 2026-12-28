//! A shell like yours with everything on at once: your files, powerlevel10k, the
//! suggestions, fzf's keys, and nosh at the end of `.zshrc.local`, with the
//! settings of `config/ejemplo-clasico.toml`. Each feature once, from the first prompt.

use crate::{peek, shell};
use nosh_lab::{Home, Shell};
use std::time::Duration;

/// `config/ejemplo-clasico.toml`: the logo of the system and the blues.
const CLASSIC: &str = "mark = \"logo\"\naccent = \"blue\"\n";
const BLUE: &str = "#60a5fa";
/// Everything but the machine: in a container the logo is a box and its name.
const PIECES: &str = "result,dir,git,vpn,target";

/// The logo of the system these tests run on.
fn logo() -> &'static str {
    let system = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    if system.lines().any(|l| l == "ID=kali") {
        "\u{f327}"
    } else {
        "\u{f303}"
    }
}

fn home() -> Home {
    let mut home = Home::like_yours().unwrap();
    home.background = Some("rgb:1616/1818/1d1d".to_owned());
    home.write(".config/nosh/config.toml", CLASSIC).unwrap();
    home.set("NOSH_PIECES", PIECES);
    // Also where the `.zshrc` does not say it.
    let local = std::fs::read_to_string(home.path().join(".zshrc.local")).unwrap();
    home.write(".zshrc.local", &format!("setopt share_history\n{local}"))
        .unwrap();
    for (name, text) in [
        (
            "SecLists/Discovery/Web-Content/common.txt",
            "admin\nlogin\n",
        ),
        (
            "SecLists/Discovery/Web-Content/raft-medium-directories.txt",
            "a\n",
        ),
        ("olmeca/scans/full.nmap", "22/tcp open ssh\n"),
        ("hashes.txt", "x\n"),
    ] {
        home.write(name, text).unwrap();
    }
    home
}

/// What the shell writes from its start, with the same keys each time.
fn said(home: &Home) -> Option<(String, String)> {
    // What one leaves in the history would be a suggestion for the next.
    let _ = std::fs::remove_file(home.path().join(".zsh_history"));
    let mut shell = shell(home)?;
    shell.quiet(Duration::from_millis(500));
    for line in [
        "echo 1.1.1.5 'a' | cat",
        "nope --x",
        "cd /etc",
        "print $path[-1]:t $+functions[nosh] ${(k)functions[(I)_nosh*]} $+_nosh_fd",
    ] {
        // One key when the one before is done with: two that are read together
        // are drawn together.
        for key in line.bytes().chain(*b"\r") {
            shell.send(&[key]);
            shell.quiet(Duration::from_millis(15));
        }
        shell.quiet(Duration::from_millis(300));
    }
    for keys in ["ls /et\t", "^U", "abc^C", "^[[A", "^U"] {
        shell.send(&nosh_lab::keys(keys));
        shell.quiet(Duration::from_millis(300));
    }
    let raw = String::from_utf8_lossy(&shell.raw).into_owned();
    let mut screens = shell.text();
    // fzf draws while it reads: what it writes depends on the moment, and the
    // screen it ends with does not.
    shell.send(b"\x12");
    shell.until(5, |s| s.text().contains("3/3"));
    shell.quiet(Duration::from_millis(300));
    screens.push_str(&shell.text());
    Some((screens, raw))
}

#[test]
fn with_nosh_0_it_is_the_shell_as_it_was() {
    let mut home = home();
    let file = ".zshrc.local";
    let local = std::fs::read_to_string(home.path().join(file)).unwrap();
    // powerlevel10k says `loading` for as long as git takes, which is another
    // each time.
    let local = format!("POWERLEVEL9K_DISABLE_GITSTATUS=true\n{local}");
    home.write(file, &local.replace("source $NOSH_LAB_PLUGIN", ":"))
        .unwrap();
    // The first one leaves compdump and the caches of powerlevel10k.
    let Some(_) = said(&home) else { return };
    let (screen, raw) = said(&home).unwrap();
    home.write(file, &local).unwrap();
    home.set("NOSH", "0");
    let (now, now_raw) = said(&home).unwrap();
    assert_eq!(now, screen);
    let at = raw
        .bytes()
        .zip(now_raw.bytes())
        .take_while(|(a, b)| a == b)
        .count();
    assert!(
        now_raw == raw,
        "byte by byte, up to {at} of {}:\n{:?}\n{:?}",
        raw.len(),
        String::from_utf8_lossy(&raw.as_bytes()[at.saturating_sub(80)..(at + 200).min(raw.len())]),
        String::from_utf8_lossy(
            &now_raw.as_bytes()[at.saturating_sub(80)..(at + 200).min(now_raw.len())]
        ),
    );
    assert!(home.daemon().is_none(), "and nobody is there");
}

/// Ends whatever is on the line with Ctrl+C, and the shell is as new: it runs
/// the next command, and nothing of nosh or of zsh complains.
#[track_caller]
fn left(shell: &mut Shell, after: &str) {
    let from = shell.raw.len();
    shell.send(b"\x03");
    // What is typed before the next line begins goes with the one that is left.
    let begins = b"\x1b[?2004h";
    shell.until(5, |s| {
        s.raw[from..].windows(begins.len()).any(|w| w == begins)
    });
    shell.settle();
    shell.type_text("print fine$((40 + 2))");
    shell.send(b"\r");
    let ran = shell.until(5, |s| s.text().contains("\nfine42"));
    shell.settle();
    assert!(ran, "after {after}:\n{}", shell.text());
    let last = shell.rows().pop().unwrap_or_default();
    assert!(last.contains('❯'), "after {after}: {:?}", shell.rows());
    clean(shell, after);
    shell.send(b"\x0c");
    shell.settle();
}

#[track_caller]
fn clean(shell: &Shell, after: &str) {
    let all = String::from_utf8_lossy(&shell.raw).into_owned();
    for word in [
        "_nosh_",
        "bad math",
        "bad pattern",
        "bad output",
        "read-only",
        "not an identifier",
        "parse error",
        "no such widget",
        "not a valid",
        "unknown file attribute",
    ] {
        assert!(
            !all.contains(word),
            "after {after}, {word:?}:\n{}",
            shell.text()
        );
    }
}

fn keys(shell: &mut Shell, keys: &str) {
    shell.send(&nosh_lab::keys(keys));
    shell.quiet(Duration::from_millis(80));
}

#[test]
fn every_way_of_writing_a_line() {
    let home = home();
    home.append(
        ".zshrc.local",
        "bindkey '^Xr' history-incremental-search-backward\n",
    )
    .unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    clean(&shell, "the start");
    let suggests = peek(&mut shell, "print $+functions[_zsh_autosuggest_start]") == "1";
    shell.type_text("echo 10.10.10.5 una sugerencia larga");
    shell.enter();
    keys(&mut shell, "^L");

    if suggests {
        shell.type_text("echo 10.1");
        shell.quiet(Duration::from_millis(100));
        assert!(
            shell.text().contains("sugerencia larga"),
            "{}",
            shell.text()
        );
        left(&mut shell, "a suggestion");
        shell.type_text("echo 10.1");
        shell.quiet(Duration::from_millis(100));
        // A word of it, and then all: each has its colors once it is taken.
        keys(&mut shell, "\\ef");
        keys(&mut shell, "\\e[C");
        assert!(
            shell
                .text()
                .contains("❯ echo 10.10.10.5 una sugerencia larga")
        );
        assert!(shell.look("10.10.10.5").is_some_and(|l| l.bold));
        assert_eq!(shell.look("sugerencia").unwrap().fg, "");
        left(&mut shell, "a suggestion that was taken");
    }

    // The search of zsh: its line stays, with the colors of what it finds.
    keys(&mut shell, "^Xrsugeren");
    assert!(
        shell.text().contains("bck-i-search: sugeren_"),
        "{}",
        shell.text()
    );
    assert!(shell.look("10.10.10.5").is_some_and(|l| l.bold));
    left(&mut shell, "a search");
    keys(&mut shell, "^Xrsugeren");
    keys(&mut shell, "^E x");
    assert!(shell.text().contains("larga x") && !shell.text().contains("i-search"));
    left(&mut shell, "a search that found it");

    // A list, a menu, and leaving both.
    shell.type_text("nmap -s\t");
    assert!(
        shell.text().contains("Solo descubre hosts"),
        "{}",
        shell.text()
    );
    left(&mut shell, "a list");
    shell.type_text("nmap -s\t\t");
    keys(&mut shell, "\\e[B\\e[B");
    // In zsh, Ctrl+C in a menu leaves the menu, and the line stays.
    keys(&mut shell, "^C");
    left(&mut shell, "a menu");
    shell.type_text("cat hash\t");
    assert!(shell.text().contains("cat hashes.txt"), "{}", shell.text());
    left(&mut shell, "a file");

    // Many lines at once, with a quote that goes through some of them.
    let many: String = (0..30)
        .map(|n| format!("echo 'l{n}\nll{n}' 10.0.0.{n}\n"))
        .collect();
    shell.paste(&many);
    left(&mut shell, "a paste of sixty lines");
    shell.paste("echo uno\necho dos 10.10.10.5\necho 'tres\ncuatro'");
    shell.send(b"\r");
    assert!(
        shell.until(5, |s| s.text().contains("\ntres\ncuatro\n")),
        "{}",
        shell.text()
    );
    left(&mut shell, "a paste that was run");
    // Without the marks of a paste, as some terminals do.
    shell.send(b"echo suelto; echo 'a\rb'\r");
    assert!(
        shell.until(5, |s| s.text().contains("\na\nb\n")),
        "{}",
        shell.text()
    );
    left(&mut shell, "a paste without its marks");

    // A very long line: up, down, in the middle, and out.
    shell.paste(&format!("echo {}", "10.10.10.5 'a b' ".repeat(180)));
    keys(&mut shell, "^A");
    keys(&mut shell, "^E");
    keys(&mut shell, "^W^Wx");
    left(&mut shell, "a line of three thousand letters");

    // The pickers, and leaving them.
    for (key, what) in [
        ("^T", "hashes.txt"),
        ("^R", "sugerencia"),
        ("\\ec", "olmeca"),
    ] {
        shell.type_text("echo ");
        keys(&mut shell, key);
        assert!(
            shell.until(5, |s| s.text().contains(what)),
            "{key}: {}",
            shell.text()
        );
        keys(&mut shell, "^C");
        left(&mut shell, key);
    }
}

#[test]
fn the_same_with_the_keys_of_vi() {
    let home = home();
    // Where it is usually said: before nosh.
    let local = std::fs::read_to_string(home.path().join(".zshrc.local")).unwrap();
    home.write(
        ".zshrc.local",
        &format!("bindkey -v\nKEYTIMEOUT=1\n{local}"),
    )
    .unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    let ip = |s: &Shell| s.look("10.10.10.5").is_some_and(|l| l.bold);
    shell.type_text("echo 10.10.10.5 dos");
    shell.enter();
    shell.type_text("echo 10.10.10.6 dos");
    // Escape, back three words, another in the place of that one.
    shell.send(b"\x1b");
    shell.quiet(Duration::from_millis(100));
    keys(&mut shell, "0Wcw10.10.10.5");
    assert!(
        shell.text().contains("❯ echo 10.10.10.5 dos"),
        "{}",
        shell.text()
    );
    // `cw` stops at the dot: what was after it stays.
    left(&mut shell, "a word changed in vi");
    shell.type_text("echo 10.10.10.5 dos");
    shell.send(b"\x1b");
    shell.quiet(Duration::from_millis(100));
    // What is selected is seen, over its colors.
    keys(&mut shell, "0Wv$");
    assert!(
        shell.looks("10.10.10.5").unwrap()[2].inverse,
        "{}",
        shell.text()
    );
    shell.send(b"\x1b");
    shell.quiet(Duration::from_millis(100));
    assert!(ip(&shell), "{}", shell.text());
    left(&mut shell, "a selection in vi");
    // The search of vi writes under the line too.
    shell.send(b"\x1b");
    shell.quiet(Duration::from_millis(100));
    keys(&mut shell, "/10.5");
    keys(&mut shell, "^M");
    assert!(
        shell.text().contains("❯ echo 10.10.10.5 dos"),
        "{}",
        shell.text()
    );
    assert!(ip(&shell));
    left(&mut shell, "a search in vi");
    shell.type_text("nmap --min-ra\t");
    assert!(shell.text().contains("nmap --min-rate"), "{}", shell.text());
    left(&mut shell, "Tab in vi");
}

/// The order of a first day, in one shell and then in two.
#[test]
fn each_thing_once() {
    let home = home();
    let Some(mut one) = shell(&home) else {
        return;
    };
    assert_eq!(
        one.rows(),
        ["", &format!("{}  \u{f015} ~ ❯", logo())],
        "not a word more"
    );
    assert_eq!(one.look(logo()).unwrap().fg, BLUE);
    let line = |shell: &mut Shell, text: &str| {
        shell.type_text(text);
        shell.enter();
    };
    line(&mut one, "cd olmeca; eng new olmeca --scope 10.10.11.0/24");
    line(&mut one, "target set 10.10.11.42");
    let shown = |s: &Shell| {
        s.rows()
            .pop()
            .is_some_and(|r| r.trim_end().ends_with("10.10.11.42"))
    };
    assert!(one.until(5, shown), "{:?}", one.rows());
    assert_eq!(
        one.look(" 10.10.11.42 ").unwrap().bg,
        "#26374e",
        "on its box"
    );

    // The colors know the tool, the target and who is out.
    one.type_text("nmap -sV --min-rato 10.10.11.42 10.10.12.9 ");
    assert!(
        one.look("--min-rato").unwrap().underline,
        "there is no such flag"
    );
    assert!(
        one.look("10.10.12.9").unwrap().underline,
        "out of the engagement"
    );
    left(&mut one, "colors");
    // Tab: a flag, a value, a table by name, and a wordlist.
    for (typed, wanted) in [
        ("nmap --min-ra\t", "nmap --min-rate"),
        ("john --form\t", "john --format="),
        ("ffuf -w comm\t", "Web-Content/common.txt"),
    ] {
        one.type_text(typed);
        assert!(one.text().contains(wanted), "{typed}: {}", one.text());
        left(&mut one, typed);
    }
    one.type_text("hashcat -m kerbe\t\t");
    assert!(one.text().contains("13100 "), "{}", one.text());
    keys(&mut one, "^C");
    left(&mut one, "a table");
    // A template: the target is in its place, and Enter does not run holes.
    line(&mut one, "nosh tpl gobuster-dns");
    one.settle();
    assert!(
        one.text().contains("gobuster dns --domain"),
        "{}",
        one.text()
    );
    left(&mut one, "a template");
    // The wordlists of what the flag wants, and a file from anywhere.
    home.nosh(&["locate", "--refresh"]).unwrap();
    one.type_text("ffuf -u http://$TARGET/FUZZ -w ");
    keys(&mut one, "\\eicommon");
    keys(&mut one, "^M");
    assert!(
        one.text()
            .contains("-w ~/SecLists/Discovery/Web-Content/common.txt"),
        "{}",
        one.text()
    );
    left(&mut one, "a wordlist");
    one.type_text("cat ");
    keys(&mut one, "^Tfull.nmap");
    keys(&mut one, "^M");
    assert!(one.text().contains("cat scans/full.nmap"), "{}", one.text());
    left(&mut one, "a file");
    assert!(peek(&mut one, "nosh locate full.nmap").ends_with("olmeca/scans/full.nmap"));

    // Another terminal: the same target, and it can change it.
    let mut two = Shell::start(&home).unwrap();
    assert_eq!(
        peek(&mut two, "print $TARGET $NOSH_ENG"),
        "10.10.11.42 olmeca"
    );
    line(&mut two, "target set 10.10.11.7");
    let moved = |s: &Shell| {
        s.rows()
            .pop()
            .is_some_and(|r| r.trim_end().ends_with("10.10.11.7"))
    };
    assert!(one.until(5, moved), "without a key: {:?}", one.rows());

    // A password: dimmed while it is typed, and in no file.
    one.type_text("nxc smb $TARGET -u ana -p 'Verano 2026!' --shares");
    assert_eq!(one.look("Verano 2026!").unwrap().fg, "#687084");
    one.enter();
    line(&mut one, "note firma apagada");
    let log = home.nosh(&["log"]).unwrap();
    assert!(
        log.contains("-p $NOSH_SECRET_1 --shares") && log.contains("firma apagada"),
        "{log}"
    );
    let report = home.nosh(&["log", "export"]).unwrap();
    assert!(report.contains("| firma apagada |"), "{report}");
    let history = std::fs::read_to_string(home.path().join(".zsh_history")).unwrap();
    assert!(history.contains("-p $NOSH_SECRET_1 --shares"), "{history}");
    assert_eq!(crate::engage::anywhere(&home, "Verano 2026!"), None);

    // The settings, from the terminal, and every shell is another.
    line(&mut one, "nosh config --tui");
    let open = |s: &Shell| s.screen().alternate_screen() && s.text().contains("enter");
    assert!(one.until(10, open), "{}", one.text());
    // What the font has, and something behind the pieces.
    keys(&mut one, "1");
    let there = |s: &Shell| {
        let text = s.text();
        text.lines()
            .any(|l| l.starts_with('▌') && l.contains("Relleno"))
    };
    for _ in 0..30 {
        if there(&one) {
            break;
        }
        keys(&mut one, "\\e[B");
    }
    keys(&mut one, "\\e[C");
    keys(&mut one, "^M");
    assert!(
        two.until(5, |s| s.text().contains('\u{e0b6}')),
        "{:?}",
        two.rows()
    );
    clean(&one, "the day");
    clean(&two, "the day");
}

/// Spanish also with a system in English, and English when it is asked for.
#[test]
fn one_language_for_everything() {
    for (lang, flag, picker, order) in [
        (
            "",
            "Solo descubre hosts, sin puertos",
            "líneas",
            "no hay engagement activo",
        ),
        (
            "en",
            "Host discovery only, no ports",
            "lines",
            "no engagement is active",
        ),
    ] {
        let mut home = home();
        home.set("LANG", "en_US.UTF-8");
        // Not exported: that is how one would write it.
        home.write(
            ".zshrc.local",
            &format!(
                "{}{}source $NOSH_LAB_PLUGIN\n",
                "path=( ${(s.:.)NOSH_LAB_PATH} )\n",
                if lang.is_empty() {
                    String::new()
                } else {
                    format!("NOSH_LANG={lang}\n")
                }
            ),
        )
        .unwrap();
        let Some(mut shell) = shell(&home) else {
            return;
        };
        shell.type_text("nmap -s\t");
        assert!(shell.text().contains(flag), "{lang}: {}", shell.text());
        left(&mut shell, "Tab");
        home.nosh(&["locate", "--refresh"]).unwrap();
        shell.type_text("ffuf -w ");
        keys(&mut shell, "\\eicommon");
        assert!(shell.text().contains(picker), "{lang}: {}", shell.text());
        keys(&mut shell, "\\e");
        left(&mut shell, "a picker");
        let said = peek(&mut shell, "nosh eng 2>&1");
        assert!(said.to_lowercase().contains(order), "{lang}: {said}");
    }
}

/// kitty starts zsh from a folder of its own, puts its marks around each
/// prompt and its hooks after everybody else's.
#[test]
fn as_kitty_starts_it() {
    let place = "/usr/lib/kitty/shell-integration/zsh";
    if !std::path::Path::new(place).is_dir() {
        eprintln!("skipped: no kitty here");
        return;
    }
    let mut home = home();
    let own = home.path().to_string_lossy().into_owned();
    home.set("ZDOTDIR", place)
        .set("KITTY_ORIG_ZDOTDIR", &own)
        .set("KITTY_SHELL_INTEGRATION", "enabled")
        .set("KITTY_WINDOW_ID", "1")
        .set("TERM", "xterm-kitty");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    assert_eq!(shell.rows(), ["", &format!("{}  \u{f015} ~ ❯", logo())]);
    let marks = |shell: &Shell, mark: &str| {
        String::from_utf8_lossy(&shell.raw)
            .matches(&format!("\x1b]133;{mark}"))
            .count()
    };
    for (line, last) in [
        ("cd /etc", ""),
        ("false", "× 1"),
        ("target set 10.10.11.42", "10.10.11.42"),
    ] {
        shell.type_text(line);
        shell.enter();
        let row = shell.rows().pop().unwrap_or_default();
        assert!(
            row.starts_with(logo()) && row.trim_end().ends_with(last),
            "{line}: {row}"
        );
    }
    assert!(
        shell
            .text()
            .contains("❯ cd /etc\n❯ false\n❯ target set 10.10.11.42\n"),
        "{}",
        shell.text()
    );
    // What kitty goes from prompt to prompt with, and the end of each command.
    assert!(
        marks(&shell, "A") >= 4 && marks(&shell, "C") == 3,
        "{}",
        marks(&shell, "A")
    );
    assert_eq!(marks(&shell, "D"), 3);
    shell.type_text("nmap -s\t");
    assert!(
        shell.text().contains("Solo descubre hosts"),
        "{}",
        shell.text()
    );
    left(&mut shell, "a list in kitty");
}

/// A `.zshrc` that in i3 loads one more file after nosh, which changes the colors
/// of others and tells powerlevel10k to start again.
#[test]
fn in_an_i3_session() {
    let mut home = home();
    home.set("XDG_SESSION_TYPE", "x11");
    home.write(
        ".config/i3-local/shell/mono.zsh",
        "typeset -gA ZSH_HIGHLIGHT_STYLES\nZSH_HIGHLIGHT_STYLES[command]='fg=7'\n\
         (( $+functions[p10k] )) && p10k reload\n",
    )
    .unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    for line in ["cd olmeca", "false"] {
        shell.type_text(line);
        shell.enter();
        shell.quiet(Duration::from_millis(300));
    }
    let last = shell.rows().pop().unwrap();
    assert!(
        last.starts_with(logo()) && last.trim_end().ends_with("× 1"),
        "{last}"
    );
    left(&mut shell, "p10k reload");
    let hooks = peek(&mut shell, "print $precmd_functions $preexec_functions");
    assert!(!hooks.contains("p9k"), "{hooks}");
}

/// Typed in an open terminal, `NOSH=0` is heard at the next prompt, and gives
/// everything back; and so is `NOSH=1`.
#[test]
fn all_of_it_off_and_on_again() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    let key = "print -r -- ${$(bindkey '^R')[2]} ${$(bindkey '^T')[2]}";
    assert_eq!(peek(&mut shell, key), "nosh-history nosh-files");
    let widgets = peek(&mut shell, "print $+widgets[fzf-history-widget]") == "1";
    for _ in 0..2 {
        shell.type_text("NOSH=0");
        shell.enter();
        shell.quiet(Duration::from_millis(400));
        let theirs = if widgets {
            "fzf-"
        } else {
            "history-incremental"
        };
        let now = peek(&mut shell, key);
        assert!(now.starts_with(theirs), "{now}");
        shell.type_text("nmap -s\t");
        assert!(!shell.text().contains("Solo descubre"), "{}", shell.text());
        shell.send(b"\x03");
        shell.settle();
        shell.type_text("echo 10.10.10.5 ");
        shell.quiet(Duration::from_millis(200));
        assert!(
            !shell.look("10.10.10.5").is_some_and(|l| l.bold),
            "{}",
            shell.text()
        );
        shell.send(b"\x15");
        shell.type_text("mitool --password Secreto1");
        shell.enter();
        let history = std::fs::read_to_string(home.path().join(".zsh_history")).unwrap();
        assert!(
            history.contains("--password Secreto1"),
            "the history as it was"
        );
        shell.type_text("unset NOSH");
        shell.enter();
        shell.quiet(Duration::from_millis(400));
        assert_eq!(peek(&mut shell, key), "nosh-history nosh-files");
        assert!(shell.rows().pop().unwrap().starts_with(logo()));
        shell.type_text("echo 10.10.10.5 ");
        assert!(shell.look("10.10.10.5").unwrap().bold);
        left(&mut shell, "off and on");
    }
}
