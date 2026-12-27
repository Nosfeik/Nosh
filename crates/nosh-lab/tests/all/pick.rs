//! The pickers, with their keys, in a real zsh. What is looked at is the
//! screen, as whoever sits in front of it.

use crate::{peek, shell};
use nosh_lab::{Home, SIGKILL, Shell, signal};
use std::time::Duration;

const GHOST: char = '\u{f165d}';

/// A home with something in it, and a shell in `~/work`.
fn home() -> Home {
    let mut home = Home::plain().unwrap();
    home.write(
        ".zshrc",
        "PS1='> '\nHISTFILE=~/.zsh_history HISTSIZE=1000 SAVEHIST=1000\nsetopt share_history\nNOSH_TOOLS=0\n\
         source $NOSH_LAB_PLUGIN\ncd ~/work\n",
    )
    .unwrap();
    home.write(
        ".zsh_history",
        ": 1766790000:0;nmap -sV 10.10.10.5\n: 1766790100:0;echo uno\n: 1766790200:0;nmap -sV 10.10.10.5\n\
         : 1766790300:0;echo 'dos\\\ntres'\n",
    )
    .unwrap();
    for (name, text) in [
        ("work/scans/full.nmap", "22/tcp open ssh\n"),
        ("work/scans/udp.nmap", "161/udp open snmp\n"),
        ("work/un nombre raro.txt", "x\n"),
        ("work/sub/deep/x", "x\n"),
        ("other/notes.md", "# notes\n"),
        (
            "SecLists/Discovery/Web-Content/common.txt",
            "admin\nlogin\nimages\n",
        ),
        ("SecLists/Discovery/Web-Content/big.txt", "a\nb\n"),
        ("SecLists/Discovery/DNS/namelist.txt", "www\nmail\n"),
        ("mine/claves.txt", "Verano2026\n"),
    ] {
        home.write(name, text).unwrap();
    }
    // The prompt has a ghost of its own, and takes rows.
    home.set("NOSH_WORDLISTS", "~/mine").set("NOSH_PROMPT", "0");
    home
}

/// Waits until the daemon has said the keys and the index is there.
fn ready(home: &Home, shell: &mut Shell) {
    assert!(shell.until(5, |_| home.daemon().is_some()));
    home.nosh(&["locate", "--refresh"]).unwrap();
    shell.settle();
}

fn press(shell: &mut Shell, keys: &str) {
    shell.send(&nosh_lab::keys(keys));
    shell.quiet(Duration::from_millis(120));
}

/// The rows of the screen that have something.
fn rows(shell: &Shell) -> Vec<String> {
    let text = shell.text();
    text.lines()
        .map(|l| l.trim_end().to_owned())
        .filter(|l| !l.is_empty())
        .collect()
}

/// What the ghost is on.
fn here(shell: &Shell) -> String {
    let row = rows(shell).into_iter().find(|r| r.starts_with(GHOST));
    let row = row.unwrap_or_default().replace(GHOST, "");
    row.split('│').next().unwrap_or_default().trim().to_owned()
}

/// The line that is being typed, without the prompt.
fn line(shell: &mut Shell) -> String {
    shell.settle();
    rows(shell)
        .last()
        .map(|r| r.trim_start_matches("> ").to_owned())
        .unwrap_or_default()
}

#[test]
fn a_file_goes_where_the_cursor_is() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    shell.type_text("cat  | wc");
    press(&mut shell, "^B^B^B^B^B");
    let before = shell.text();
    press(&mut shell, "^T");
    assert!(shell.text().contains("scans/"), "\n{}", shell.text());
    // Leaving gives back the same screen, and the cursor in its place.
    press(&mut shell, "\\e");
    assert_eq!(shell.text(), before);
    assert_eq!(shell.screen().cursor_position().1, 6);

    press(&mut shell, "^Tudp");
    assert_eq!(here(&shell), "scans/udp.nmap");
    let looks = shell.looks("scans/udp.nmap").unwrap();
    assert_eq!(looks[6].fg, "#60a5fa", "what was typed is marked");
    assert_ne!(looks[10].fg, "#60a5fa");
    assert!(
        shell.text().contains("161/udp open snmp"),
        "\n{}",
        shell.text()
    );
    press(&mut shell, "^M");
    assert_eq!(line(&mut shell), "cat scans/udp.nmap | wc");
    assert_eq!(
        rows(&shell).len(),
        rows(&shell).iter().filter(|r| !r.contains('│')).count()
    );
}

#[test]
fn what_was_just_made_is_there_and_what_is_gone_is_not() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    home.write("work/loot/recien.txt", "").unwrap();
    std::fs::remove_file(home.path().join("work/scans/full.nmap")).unwrap();
    press(&mut shell, "^Trecien");
    assert_eq!(here(&shell), "loot/recien.txt");
    press(&mut shell, "^U");
    press(&mut shell, "full.nmap");
    assert_eq!(here(&shell), "", "\n{}", shell.text());
    press(&mut shell, "\\e");
}

#[test]
fn the_daemon_makes_the_index_by_itself() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    let has = |home: &Home| {
        let files = std::fs::read_dir(home.path().join(".cache/nosh"));
        let mut names = files.into_iter().flatten().flatten().map(|f| f.file_name());
        names.any(|n| n.to_string_lossy().ends_with(".idx"))
    };
    assert!(!has(&home), "a shell that starts goes first");
    assert!(shell.until(6, |_| has(&home)));
    assert_eq!(
        peek(&mut shell, "nosh locate claves"),
        home.path().join("mine/claves.txt").to_string_lossy()
    );
}

#[test]
fn several_files_and_names_with_blanks() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    shell.type_text("ls ");
    press(&mut shell, "^Tnmap$");
    press(&mut shell, "^I^I");
    assert!(shell.text().contains("•2"), "\n{}", shell.text());
    press(&mut shell, "^M");
    assert_eq!(line(&mut shell), "ls scans/udp.nmap scans/full.nmap");
    // What is written under the cursor is what is looked for, and goes away.
    press(&mut shell, "^U");
    shell.type_text("ls raro");
    press(&mut shell, "^T");
    assert_eq!(here(&shell), "un nombre raro.txt");
    press(&mut shell, "^M");
    assert_eq!(line(&mut shell), "ls 'un nombre raro.txt'");
    press(&mut shell, "^M");
    assert!(
        shell.text().contains("\nstand-in ls un nombre raro.txt"),
        "\n{}",
        shell.text()
    );
}

#[test]
fn a_wordlist_of_what_the_option_wants() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    shell.type_text("gobuster dns --domain x.htb -w ");
    press(&mut shell, "\\ei");
    let seen = shell.text();
    assert!(
        seen.contains("Subdominios") && seen.contains("namelist.txt"),
        "\n{seen}"
    );
    assert!(!seen.contains("common.txt"), "\n{seen}");
    // How many lines it has, and how it starts.
    assert!(
        seen.contains("2 líneas") && seen.contains("mail"),
        "\n{seen}"
    );
    // Backspace takes the filter off.
    press(&mut shell, "^?");
    assert!(shell.text().contains("common.txt"), "\n{}", shell.text());
    press(&mut shell, "claves");
    assert_eq!(here(&shell).split("  ").next(), Some("mine/claves.txt"));
    press(&mut shell, "^M");
    assert_eq!(
        line(&mut shell),
        "gobuster dns --domain x.htb -w ~/mine/claves.txt"
    );
    // The one that was used goes first the next time.
    press(&mut shell, "^U");
    press(&mut shell, "\\ei");
    assert!(
        here(&shell).starts_with("mine/claves.txt"),
        "\n{}",
        shell.text()
    );
}

#[test]
fn a_list_used_in_a_command_goes_first_too() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    let said = shell.run("ffuf -u http://x/FUZZ -w ~/SecLists/Discovery/Web-Content/big.txt");
    assert!(said.starts_with("stand-in ffuf"), "{said}");
    shell.settle();
    press(&mut shell, "\\ei");
    assert!(here(&shell).contains("big.txt"), "\n{}", shell.text());
}

#[test]
fn the_history_comes_back_whole() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    press(&mut shell, "^R");
    let seen = rows(&shell);
    assert_eq!(
        seen.iter().filter(|r| r.contains("nmap -sV")).count(),
        1,
        "{seen:?}"
    );
    assert!(shell.text().contains("2025"), "the date\n{}", shell.text());
    press(&mut shell, "tres");
    press(&mut shell, "^M");
    let seen = shell.text();
    assert!(
        seen.contains("echo 'dos\n") && seen.contains("tres'"),
        "\n{seen}"
    );
    press(&mut shell, "^C");

    // Where it ran, of the ones of this session.
    shell.run("cd ../other");
    shell.type_text("echo cuatro");
    press(&mut shell, "^M");
    press(&mut shell, "^Rcuatro");
    assert!(shell.text().contains("~/other"), "\n{}", shell.text());
    press(&mut shell, "\\e");
    let kept = std::process::Command::new("grep")
        .args(["-rlE", "cuatro|10.10.10.5"])
        .arg(home.path())
        .output()
        .unwrap();
    let kept = String::from_utf8_lossy(&kept.stdout).into_owned();
    let others: Vec<&str> = kept
        .lines()
        .filter(|l| !l.ends_with(".zsh_history"))
        .collect();
    assert!(
        others.is_empty(),
        "nothing typed is written anywhere: {others:?}"
    );
}

#[test]
fn going_to_a_folder_keeps_the_line() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    shell.type_text("ls -la");
    press(&mut shell, "\\ecdeep");
    assert_eq!(here(&shell), "sub/deep/");
    press(&mut shell, "^M");
    assert_eq!(line(&mut shell), "ls -la");
    assert_eq!(peek(&mut shell, "print -P %~"), "~/work/sub/deep");
    // It is remembered.
    shell.run("cd ~/other");
    press(&mut shell, "\\ec");
    assert_eq!(here(&shell), "~/work/sub/deep/");
    press(&mut shell, "\\e");
    // And from a file, to where it is.
    press(&mut shell, "^Tfull.nmap");
    press(&mut shell, "\\e^M");
    assert_eq!(peek(&mut shell, "print -P %~"), "~/work/scans");
}

#[test]
fn targets_are_set_or_written() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    shell.run("NOSH_TARGETS=$'10.10.10.5\\ndc01.corp.local'");
    shell.type_text("ping ");
    press(&mut shell, "\\eodc01");
    press(&mut shell, "^M");
    assert_eq!(line(&mut shell), "ping dc01.corp.local");
    press(&mut shell, "^U");
    press(&mut shell, "\\eo10.10");
    press(&mut shell, "^M");
    assert_eq!(peek(&mut shell, "print $TARGET"), "10.10.10.5");
}

#[test]
fn with_an_engagement_its_targets_and_its_log_are_there() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    shell.run("nosh eng new corp");
    shell.run("nosh target set 10.10.10.5");
    shell.run("nosh target set dc01.corp.local");
    press(&mut shell, "\\eo");
    let seen = shell.text();
    assert!(
        seen.contains("10.10.10.5") && seen.contains("$TARGET"),
        "\n{seen}"
    );
    assert_eq!(here(&shell).split(' ').next(), Some("dc01.corp.local"));
    press(&mut shell, "10.10");
    press(&mut shell, "^M");
    shell.settle();
    assert_eq!(peek(&mut shell, "print $TARGET"), "10.10.10.5");
    // Where a line ran is in the log, also for another daemon.
    shell.run("cd ~/other");
    shell.type_text("echo cinco");
    press(&mut shell, "^M");
    shell.run("cd ~/work");
    home.nosh(&["quit"]).unwrap();
    shell.settle();
    press(&mut shell, "^Recho cinco");
    assert!(shell.text().contains("~/other"), "\n{}", shell.text());
}

#[test]
fn a_template_is_put_with_its_holes() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    press(&mut shell, "\\eenmap udp");
    press(&mut shell, "^M");
    assert!(
        line(&mut shell).starts_with("nmap -sU"),
        "\n{}",
        shell.text()
    );
}

#[test]
fn what_is_typed_right_after_is_not_lost() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    for _ in 0..5 {
        shell.type_text("cat ");
        // All at once: the key, a name, Enter, and more of the line.
        shell.send(b"\x14udp\r| wc -l");
        assert!(
            shell.until(5, |s| s.text().trim_end().ends_with("udp.nmap | wc -l")),
            "\n{}",
            shell.text()
        );
        press(&mut shell, "^U");
    }
}

#[test]
fn the_mouse_chooses() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    shell.type_text("cat ");
    press(&mut shell, "^Tnmap$");
    let row = shell
        .text()
        .lines()
        .position(|l| l.contains("full.nmap"))
        .unwrap()
        + 1;
    let click = format!("\\e[<0;8;{row}M\\e[<0;8;{row}m");
    press(&mut shell, "\\e[<65;8;5M");
    press(&mut shell, "\\e[<64;8;5M");
    press(&mut shell, &click);
    assert_eq!(here(&shell), "scans/full.nmap");
    press(&mut shell, &click);
    assert_eq!(line(&mut shell), "cat scans/full.nmap");
    // The terminal is left as it was: no mouse, and it echoes.
    let raw = String::from_utf8_lossy(&shell.raw).into_owned();
    assert!(raw.rfind("\x1b[?1000l") > raw.rfind("\x1b[?1000h"));
    press(&mut shell, "^U");
    shell.type_text("read -r x");
    press(&mut shell, "^M");
    shell.type_text("eco");
    assert!(shell.text().contains("\neco"), "\n{}", shell.text());
    press(&mut shell, "^M");
}

#[test]
fn at_the_foot_of_the_screen_and_with_a_line_of_several_rows() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    for _ in 0..40 {
        press(&mut shell, "^M");
    }
    shell.type_text(&format!("echo {} ", "a".repeat(300)));
    let before = rows(&shell);
    press(&mut shell, "^T");
    assert!(shell.text().contains("scans/"), "\n{}", shell.text());
    press(&mut shell, "^C");
    let after = rows(&shell);
    assert_eq!(before[before.len() - 3..], after[after.len() - 3..]);
    press(&mut shell, "^Tudp");
    press(&mut shell, "^M");
    assert!(
        line(&mut shell).ends_with("a scans/udp.nmap"),
        "\n{}",
        shell.text()
    );
}

#[test]
fn another_size_while_it_is_open() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    shell.type_text("cat ");
    press(&mut shell, "^Tnmap$");
    for (rows, columns) in [(20, 70), (12, 40), (4, 30), (2, 9), (40, 120)] {
        shell.resize(rows, columns);
        shell.quiet(Duration::from_millis(150));
        let seen = shell.text();
        if rows < 5 {
            continue;
        }
        assert!(seen.contains("udp.nmap"), "{rows}x{columns}\n{seen}");
        assert_eq!(seen.matches("nmap$").count(), 1, "{rows}x{columns}\n{seen}");
    }
    press(&mut shell, "^M");
    assert_eq!(line(&mut shell), "cat scans/udp.nmap");
}

#[test]
fn a_picker_that_dies_leaves_a_shell_that_works() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    shell.type_text("echo ");
    press(&mut shell, "^T");
    let mine = format!("{}\0pick\0files", nosh_lab::binary().unwrap().display());
    let picker = std::fs::read_dir("/proc").unwrap().flatten().find_map(|p| {
        let line = std::fs::read(p.path().join("cmdline")).ok()?;
        let same = String::from_utf8_lossy(&line).starts_with(&mine);
        let cwd = std::fs::read_link(p.path().join("cwd")).ok()?;
        (same && cwd.starts_with(home.path()))
            .then(|| p.file_name().to_string_lossy().parse::<i32>().ok())?
    });
    signal(picker.expect("the picker runs"), SIGKILL);
    shell.quiet(Duration::from_millis(200));
    press(&mut shell, "^U");
    assert_eq!(peek(&mut shell, "echo ok"), "ok");
    let raw = String::from_utf8_lossy(&shell.raw).into_owned();
    assert!(raw.rfind("\x1b[?1000l") > raw.rfind("\x1b[?1000h"));
}

#[test]
fn the_keys_are_of_whoever_wants_them() {
    let home = home();
    home.append(
        ".zshrc",
        "fzf-file-widget() { LBUFFER+=theirs }; zle -N fzf-file-widget\nbindkey '^T' fzf-file-widget\n_nosh_pick_bound=(); _nosh_pick_bind\n",
    )
    .unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    let key = |shell: &mut Shell, key: &str| {
        peek(shell, &format!("print -r -- ${{$(bindkey '{key}')[2]}}"))
    };
    assert_eq!(key(&mut shell, "^T"), "nosh-files");
    // Changed with the shell open.
    home.write(
        ".config/nosh/config.toml",
        "fzf-keys = true\n[keys]\nwordlists = \"ctrl-x w\"\ntargets = \"\"\n",
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(200));
    shell.settle();
    assert_eq!(key(&mut shell, "^T"), "fzf-file-widget");
    assert_eq!(
        key(&mut shell, "^R"),
        "nosh-history",
        "fzf does not have that one here"
    );
    assert_eq!(key(&mut shell, "^Xw"), "nosh-wordlists");
    assert_eq!(key(&mut shell, "^[i"), "undefined-key");
    assert_eq!(key(&mut shell, "^[o"), "undefined-key");
    home.write(".config/nosh/config.toml", "").unwrap();
    std::thread::sleep(Duration::from_millis(200));
    shell.settle();
    assert_eq!(key(&mut shell, "^T"), "nosh-files");
    assert_eq!(key(&mut shell, "^[i"), "nosh-wordlists");
}

#[test]
fn without_the_daemon_they_still_open() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    signal(home.daemon().unwrap(), SIGKILL);
    shell.settle();
    press(&mut shell, "^Tudp");
    assert_eq!(here(&shell), "scans/udp.nmap");
    press(&mut shell, "^M");
    assert_eq!(line(&mut shell), "scans/udp.nmap");
}

#[test]
fn as_commands() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    ready(&home, &mut shell);
    let work = home.path().join("work");
    let full = format!("{}/scans/full.nmap", work.display());
    assert_eq!(peek(&mut shell, "nosh locate full nmap"), full);
    assert_eq!(
        peek(
            &mut shell,
            "a=( ${(f)\"$(nosh locate -d scans)\"} ); print $#a"
        ),
        "1"
    );
    assert_eq!(
        peek(&mut shell, "nosh locate nothing-like-this; print $?"),
        "1"
    );
    // New files are found once it is looked at again, and gone ones are not.
    home.write("work/scans/nuevo.nmap", "").unwrap();
    std::fs::remove_file(work.join("scans/udp.nmap")).unwrap();
    home.nosh(&["locate", "--refresh"]).unwrap();
    let found = peek(
        &mut shell,
        "a=( ${(f)\"$(nosh locate '.nmap$')\"} ); print ${(o)a:t}",
    );
    assert_eq!(found, "full.nmap nuevo.nmap");
    // A pipe in and out.
    shell.type_text("print -l uno dos tres | nosh pick | { read -r x; print -r -- ${(U)x} }");
    press(&mut shell, "^M");
    press(&mut shell, "tr");
    press(&mut shell, "^M");
    assert!(shell.text().contains("\nTRES\n"), "\n{}", shell.text());
}
