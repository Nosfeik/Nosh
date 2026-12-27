//! Tab, in a real zsh.

use crate::shell;
use nosh_lab::{Home, Shell};

const ZSHRC: &str = "PS1='> '
NOSH_LANG=es
autoload -U compinit && compinit -u
source $NOSH_LAB_PLUGIN
";

/// A home where completion is on, with some wordlists and files.
fn home(extra: &str) -> Home {
    let mut home = Home::plain().unwrap();
    home.write(".zshrc", &format!("{ZSHRC}{extra}")).unwrap();
    home.set("NOSH_PROMPT", "0");
    // compinit moves its dump to its place with it.
    home.real(&["mv"]).unwrap();
    let lists = "SecLists/Discovery/Web-Content";
    home.write(&format!("{lists}/raft-medium-directories.txt"), "admin\n")
        .unwrap();
    home.write(&format!("{lists}/common.txt"), "admin\nlogin\n")
        .unwrap();
    home.write("hashes.txt", "x\n").unwrap();
    home
}

/// The line being typed, without the prompt.
fn line(shell: &Shell) -> String {
    let text = shell.text();
    let at = text.rfind("> ").map_or(0, |at| at + 2);
    text[at..]
        .lines()
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_owned()
}

/// Types keys on a clean line, a group at a time.
fn press(shell: &mut Shell, keys: &[&str]) {
    shell.send(b"\x03");
    shell.settle();
    shell.send(b"\x0c");
    shell.settle();
    for keys in keys {
        shell.type_text(keys);
    }
}

#[track_caller]
fn check(shell: &mut Shell, keys: &[&str], expected: &str) {
    press(shell, keys);
    assert_eq!(line(shell), expected, "{keys:?}\n{}", shell.text());
}

#[track_caller]
fn shows(shell: &mut Shell, keys: &[&str], expected: &[&str]) {
    press(shell, keys);
    let text = shell.text();
    // The columns are as wide as they have to be.
    let text: Vec<String> = text
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    for line in expected {
        assert!(
            text.iter().any(|l| l.contains(line)),
            "{keys:?}: no {line:?} in\n{}",
            text.join("\n")
        );
    }
}

#[test]
fn tab_completes_and_lists() {
    let home = home("");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    check(&mut shell, &["nmap --min-ra\t"], "nmap --min-rate");
    shows(
        &mut shell,
        &["ffuf -m\t"],
        &["-mc -- Muestra estos códigos, o all"],
    );
    assert_eq!(line(&shell), "ffuf -m");
    // A folder has the color of paths, not the one of what belongs to the
    // target.
    press(&mut shell, &["hashcat -r \t"]);
    assert_eq!(shell.look("SecLists").unwrap().fg, "#91d993");
    // A second Tab goes into the menu; the arrows walk it, Enter chooses.
    check(&mut shell, &["hashcat -m kerbe\t"], "hashcat -m kerbe");
    check(
        &mut shell,
        &["hashcat -m kerbe\t\t", "\x1b[B", "\r"],
        "hashcat -m 13100",
    );
    check(
        &mut shell,
        &["nmap --script=vuln,smb-os\t"],
        "nmap --script=vuln,smb-os-discovery,",
    );
    check(&mut shell, &["john --form\t"], "john --format=");
    shows(&mut shell, &["nmap -T\t"], &["4 -- Agresivo"]);
    shows(
        &mut shell,
        &["gobuster dir -\t"],
        &["--url -u -- URL objetivo"],
    );
}

#[test]
fn where_zsh_changes_the_words() {
    let home = home("alias escanea='nmap -sV'\n");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    let full = "--min-rate";
    for start in [
        "sudo nmap",
        "escanea",
        "echo $(nmap",
        "cd / && nmap -p 80",
        "proxychains4 -q nmap",
    ] {
        check(
            &mut shell,
            &[&format!("{start} --min-ra\t")],
            &format!("{start} {full}"),
        );
    }
    check(
        &mut shell,
        &["ffuf -H \"X-Forwarded-F\t"],
        "ffuf -H \"X-Forwarded-For: 127.0.0.1\"",
    );
    check(
        &mut shell,
        &["ffuf -w comm\t"],
        &format!(
            "ffuf -w {}/SecLists/Discovery/Web-Content/common.txt",
            home.path().display()
        ),
    );
    check(
        &mut shell,
        &["hashcat -m 0 has\t"],
        "hashcat -m 0 hashes.txt",
    );
}

#[test]
fn the_variables_of_the_shell() {
    let home = home("");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    // As in a real day: the engagement gives them to the shell.
    shell.run("nosh target add 10.10.10.77");
    shell.run("nosh target set 10.10.10.5");
    shows(
        &mut shell,
        &["nmap \t"],
        &["$TARGET -- 10.10.10.5", "10.10.10.77"],
    );
    check(&mut shell, &["nmap 10.10.10.7\t"], "nmap 10.10.10.77");
}

#[test]
fn zsh_s_own_completions_come_back() {
    let home = home("");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    let ours = "-sn -- Solo descubre hosts, sin puertos";
    shows(&mut shell, &["nmap -s\t"], &[ours]);
    for off in [
        "NOSH_COMPLETE=0",
        "NOSH_COMPLETE_SKIP=( nmap )",
        "NOSH_COMPLETE_SKIP=( '*' )",
    ] {
        shell.run(off);
        press(&mut shell, &["nmap -s\t"]);
        let text = shell.text();
        assert!(!text.contains("Solo descubre"), "{off}\n{text}");
        assert!(text.contains("-s"), "{off}\n{text}");
        shell.send(b"\x03");
        shell.run("unset NOSH_COMPLETE NOSH_COMPLETE_SKIP");
    }
    shows(&mut shell, &["nmap -s\t"], &[ours]);
    // The daemon dies: Tab says nothing of it.
    nosh_lab::signal(home.daemon().unwrap(), nosh_lab::SIGKILL);
    check(&mut shell, &["ls hash\t"], "ls hashes.txt");
    check(
        &mut shell,
        &["hashcat -m 0 has\t"],
        "hashcat -m 0 hashes.txt",
    );
}

#[test]
fn a_tab_right_after_a_key() {
    let home = home("");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    for _ in 0..5 {
        press(&mut shell, &[]);
        // The colors of the line are on their way when the completion starts.
        shell.send(b"nmap --min-rat");
        shell.send(b"e\t");
        shell.settle();
        let text = shell.text();
        assert!(!text.contains("read-only"), "{text}");
        assert_eq!(line(&shell), "nmap --min-rate");
        assert_eq!(shell.look("--min-rate").unwrap().fg, "#4ddcdc");
    }
}

/// zsh moves and recolors what was painted when it opens a list.
#[test]
fn the_line_keeps_its_colors_with_a_list_open() {
    let home = home("");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    for line in ["nmap 10.10.10.5 -s", "ffuf -u http://10.10.10.5/FUZZ -w "] {
        press(&mut shell, &[line]);
        let before = shell.looks(line.trim_end()).unwrap();
        assert!(before.iter().any(|l| l.fg == "#f75e7d"), "{line}");
        shell.send(b"\t");
        shell.settle();
        assert!(shell.text().contains(" -- "), "{}", shell.text());
        assert_eq!(shell.looks(line.trim_end()).unwrap(), before, "{line}");
    }
}

#[test]
fn templates_and_their_holes() {
    let home = home("");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    let list = format!(
        "{}/SecLists/Discovery/Web-Content/raft-medium-directories.txt",
        home.path().display()
    );
    let filled =
        |url: &str, list: &str, out: &str| format!("ffuf -u {url}/FUZZ -w {list} -ac -c -o {out}");
    let put = "nosh tpl ffuf-dirs\r";
    // The names of what is missing, and what is known.
    check(&mut shell, &[put], &filled("{url}", &list, "ffuf.json"));
    // What is typed takes its place, and Tab goes on.
    check(
        &mut shell,
        &[put, "http://a"],
        &filled("http://a", &list, "ffuf.json"),
    );
    check(
        &mut shell,
        &[put, "http://a", "\t", "comm", "\t", "\t", "x.json"],
        &filled(
            "http://a",
            &list.replace("raft-medium-directories", "common"),
            "x.json",
        ),
    );
    // Enter does not run it with something missing.
    check(
        &mut shell,
        &[put, "\r", "b"],
        &filled("b", &list, "ffuf.json"),
    );
    // Emptied, it has its name again; and Shift+Tab goes back.
    check(
        &mut shell,
        &[put, "ab", "\x7f\x7f", "\t", "\x1b[Z", "c"],
        &filled("c", &list, "ffuf.json"),
    );
    // Something else typed around the holes does not confuse them.
    check(
        &mut shell,
        &[put, "\x01", "time ", "\t", "d"],
        &format!("time {}", filled("d", &list, "ffuf.json")),
    );
    // The words of the line look for it, and a menu when there are several.
    check(
        &mut shell,
        &["nmap udp", "\x18\x14"],
        "nmap -sU --top-ports 100 --open {target} -oA nmap/udp",
    );
    check(
        &mut shell,
        &["gobuster", "\x18\x14", "\x1b[B\x1b[B", "\r", "a.b"],
        "gobuster dns --domain a.b -w {wordlist} --resolver {resolver}",
    );
    shows(
        &mut shell,
        &["nosh tpl nmap \t"],
        &["nmap-udp -- UDP, los más comunes"],
    );
}

#[test]
fn it_works_in_a_shell_like_yours() {
    let mut home = Home::like_yours().unwrap();
    home.set("NOSH_LANG", "es");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("nmap --min-ra\t");
    assert!(shell.text().contains("nmap --min-rate"), "{}", shell.text());
    shell.type_text("\x15nmap -s\t");
    assert!(
        shell.text().contains("Solo descubre hosts"),
        "{}",
        shell.text()
    );
    shell.type_text("\x03");
    shell.enter();
    shell.type_text("nosh tpl nmap-udp\r");
    shell.type_text("10.10.10.5");
    shell.type_text("\t");
    shell.type_text("x/y");
    let text = shell.text();
    assert!(text.contains("--open 10.10.10.5 -oA x/y"), "{text}");
}

#[test]
fn where_nosh_has_nothing_zsh_may() {
    // A completer of zsh for a value nosh knows nothing of.
    let home = home(
        "_theirs() { compadd emulator-5554 }
compdef _theirs adb
",
    );
    let Some(mut shell) = shell(&home) else {
        return;
    };
    // Files, where the spec says nothing.
    check(&mut shell, &["nxc smb has\t"], "nxc smb hashes.txt");
    check(&mut shell, &["nxc --ver\t"], "nxc --verbose");
    check(&mut shell, &["adb -s emu\t"], "adb -s emulator-5554");
    shows(&mut shell, &["adb conn\t"], &["adb connect"]);
}

#[test]
fn nosh_and_its_orders() {
    let home = home("");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    // Those of this shell and those of the engagement, in one function.
    shows(&mut shell, &["nosh t\t"], &["target tpl"]);
    check(&mut shell, &["nosh target se\t"], "nosh target set");
    for option in ["ksh_arrays", "sh_word_split", "no_nomatch"] {
        shell.run(&format!("setopt {option}"));
        let said = shell.run("nosh tpl gobuster");
        assert!(said.starts_with("gobuster-dir "), "{option}: {said}");
        assert!(shell.run("nosh version").starts_with("nosh "), "{option}");
        shell.run(&format!("unsetopt {option}"));
    }
}
