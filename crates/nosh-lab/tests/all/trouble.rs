//! The daemon is not there, dies, hangs, or is of another version. The shell
//! never says a word about it and never gets stuck.

use crate::{peek, shell};
use nosh_lab::{Home, SIGCONT, SIGKILL, SIGSTOP, Shell, signal};
use std::time::{Duration, Instant};

const THEIRS: &str = "#f75e7d";

fn painted(shell: &Shell) -> bool {
    shell.look("10.10.10.5").is_some_and(|l| l.fg == THEIRS)
}

#[test]
fn without_the_binary_nothing_happens() {
    let mut home = Home::plain().unwrap();
    home.set("NOSH_BIN", "/nowhere/nosh");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    assert_eq!(shell.text().trim(), ">");
    shell.type_text("cat 10.10.10.5");
    assert!(!painted(&shell));
    assert_eq!(peek(&mut shell, "echo ok"), "ok");
}

#[test]
fn a_binary_that_does_not_run_is_given_up_in_silence() {
    let mut home = Home::plain().unwrap();
    home.write("broken", "#!/bin/sh\necho noise >&2\nexit 1\n")
        .unwrap();
    let broken = home.path().join("broken");
    std::fs::set_permissions(&broken, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    home.set("NOSH_BIN", broken.to_str().unwrap());
    let Some(mut shell) = shell(&home) else {
        return;
    };
    for _ in 0..5 {
        shell.type_text("cat 10.10.10.5");
        assert_eq!(peek(&mut shell, "echo ok"), "ok");
    }
    assert!(!shell.text().contains("noise"), "\n{}", shell.text());
    assert_eq!(peek(&mut shell, "print $_nosh_failures"), "3");
}

#[test]
fn a_daemon_that_dies_is_called_again() {
    let home = Home::plain().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("cat 10.10.10.5");
    assert!(painted(&shell));
    let before = shell.text();
    signal(home.daemon().unwrap(), SIGKILL);
    std::thread::sleep(Duration::from_millis(50));
    shell.settle();
    assert_eq!(shell.text(), before, "not a word");
    shell.type_text(" x");
    assert!(shell.until(3, painted), "\n{}", shell.text());
    assert_eq!(peek(&mut shell, "print $_nosh_failures"), "0");
}

#[test]
fn a_daemon_that_hangs_does_not_hold_the_keys() {
    let home = Home::plain().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("cat ");
    let daemon = home.daemon().unwrap();
    signal(daemon, SIGSTOP);
    let start = Instant::now();
    let text = "10.10.10.5 and a good deal more text, a key at a time";
    for key in text.chars() {
        shell.send(key.to_string().as_bytes());
        let sent = Instant::now();
        while !shell.read(Duration::from_millis(1)) {
            assert!(
                sent.elapsed() < Duration::from_millis(100),
                "stuck at {key:?}"
            );
        }
    }
    let took = start.elapsed();
    shell.settle();
    assert!(
        shell.text().contains("a key at a time"),
        "\n{}",
        shell.text()
    );
    assert!(took < Duration::from_millis(500), "{took:?}");
    // Enter waits a hundredth of a second at most.
    assert_eq!(peek(&mut shell, "echo ok"), "ok");
    signal(daemon, SIGCONT);
    shell.type_text("cat 10.10.10.5");
    assert!(shell.until(5, painted), "\n{}", shell.text());
}

#[test]
fn zsh_syntax_highlighting_comes_back_when_nosh_goes() {
    let home = Home::like_yours().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    if peek(&mut shell, "print $+functions[_nosh_hl_theirs]") != "1" {
        eprintln!("skipped: no zsh-syntax-highlighting here");
        return;
    }
    shell.run("NOSH_HIGHLIGHT=0");
    assert_eq!(peek(&mut shell, "print $+functions[_nosh_hl_theirs]"), "0");
    // It paints strings, but knows nothing of addresses.
    shell.type_text("echo 'a b' 10.10.10.5");
    assert_ne!(shell.look("a b").unwrap().fg, "");
    assert_ne!(shell.look("10.10.10.5").unwrap().fg, THEIRS);
    shell.run("NOSH_HIGHLIGHT=1");
    shell.type_text("echo 'a b' 10.10.10.5");
    assert_eq!(shell.look("10.10.10.5").unwrap().fg, THEIRS);
}

#[test]
fn an_unused_daemon_goes_away_and_comes_back() {
    let mut home = Home::plain().unwrap();
    home.set("NOSH_IDLE", "1");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("cat 10.10.10.5");
    assert!(painted(&shell));
    std::thread::sleep(Duration::from_millis(1600));
    assert!(home.daemon().is_none());
    shell.settle();
    assert!(painted(&shell), "the colors stay when it goes");
    shell.type_text(" 10.0.0.1");
    let again = |s: &Shell| s.look("10.0.0.1").is_some_and(|l| l.fg == THEIRS);
    assert!(shell.until(3, again), "\n{}", shell.text());
}

#[test]
fn a_plugin_of_another_version_brings_its_daemon() {
    let home = Home::plain().unwrap();
    // A daemon that says it is of another version, and leaves when told to.
    let old = home.path().join("run/nosh");
    std::fs::create_dir_all(&old).unwrap();
    std::fs::set_permissions(&old, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    let socket = old.join("nosh.sock");
    let listener = std::os::unix::net::UnixListener::bind(&socket).unwrap();
    let server = std::thread::spawn(move || {
        use std::io::{Read, Write};
        let mut greeted = 0;
        for stream in listener.incoming() {
            let mut stream = stream.unwrap();
            let mut chunk = [0u8; 65536];
            while let Ok(read) = stream.read(&mut chunk) {
                let text = String::from_utf8_lossy(&chunk[..read]).into_owned();
                let mut words = text.split(' ');
                let (kind, id) = (words.next().unwrap_or(""), words.next().unwrap_or("1"));
                let id = id.trim_end();
                match kind {
                    "hello" => {
                        greeted += 1;
                        write!(stream, "hello {id} 5 1 2\n0.0.91ok").unwrap();
                    }
                    "status" => write!(stream, "status {id} 7 5\nversion0.0.9").unwrap(),
                    "quit" => {
                        std::fs::remove_file(&socket).unwrap();
                        writeln!(stream, "quit {id}").unwrap();
                        return greeted;
                    }
                    _ => break,
                }
            }
        }
        greeted
    });
    let Some(mut shell) = shell(&home) else {
        return;
    };
    shell.type_text("cat 10.10.10.5");
    assert!(shell.until(3, painted), "\n{}", shell.text());
    assert_eq!(server.join().unwrap(), 1);
    assert!(home.nosh(&["status"]).unwrap().contains("version 0.1.0"));
}

#[test]
fn a_shell_that_ends_is_let_go() {
    let home = Home::plain().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    home.real(&["setsid", "sleep"]).unwrap();
    // What the shell starts has its socket too, but not where scripts put
    // their own (`exec 3<>/dev/tcp/...`).
    assert_eq!(
        peek(&mut shell, "(( _nosh_fd >= 10 )) && echo high"),
        "high"
    );
    shell.run("setsid sleep 3 &!");
    let mut other = Shell::start(&home).unwrap();
    let shells = |home: &Home| home.nosh(&["status"]).unwrap().contains("shells 2\n");
    // The two of them, and the one that asks.
    assert!(!shells(&home));
    shell.send(b"exit\r");
    std::thread::sleep(Duration::from_millis(100));
    assert!(shells(&home), "{}", home.nosh(&["status"]).unwrap());
    // Without time to say goodbye.
    other.run("setsid sleep 3 &!");
    signal(other.pid(), SIGKILL);
    drop(other);
    let _ = home.nosh(&["status"]);
    assert!(home.nosh(&["status"]).unwrap().contains("shells 1\n"));
}

#[test]
fn the_first_key_without_a_daemon_gets_its_colors_every_time() {
    let home = Home::plain().unwrap();
    home.append(".zshrc", TRACE).unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    for round in 0..40 {
        shell.send(b"\x15");
        shell.settle();
        shell.paste("cat 10.10.10.");
        home.nosh(&["quit"]).unwrap();
        // Sometimes the key comes before the shell knows that it is gone.
        shell.quiet(Duration::from_millis(round % 4 * 15));
        shell.send(b"5");
        if !shell.until(2, painted) {
            let trace = std::fs::read_to_string(home.path().join("trace")).unwrap();
            let lines: Vec<&str> = trace.lines().collect();
            panic!("round {round}:\n{}", lines[lines.len() - 30..].join("\n"));
        }
    }
}

/// Writes down what the plugin does.
const TRACE: &str = r#"
for each in ${(k)functions[(I)_nosh_*]}; do
  functions -c $each _t$each
  functions[$each]="print -r -- \$EPOCHREALTIME $each \"\${(qq)\${(@)argv//$'\n'/|}[1,3]}\" fd=\$_nosh_fd ready=\$_nosh_ready busy=\$_nosh_hl_busy fail=\$_nosh_failures >> ~/trace; _t$each \"\$@\""
done
"#;

#[test]
fn loaded_twice_and_with_strange_options() {
    let home = Home::plain().unwrap();
    home.write(
        ".zshrc",
        "PS1='> ' NOSH_PIECES=dir\nalias print='echo no' local='echo no' zle='echo no'\n\
         setopt ksh_arrays sh_word_split no_unset warn_create_global glob_subst ksh_glob\n\
         source $NOSH_LAB_PLUGIN\nsource $NOSH_LAB_PLUGIN\n",
    )
    .unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    assert_eq!(
        shell.text().trim(),
        "\u{f165d}  \u{f015} ~ ❯",
        "not a word but the prompt"
    );
    shell.type_text("cat 10.10.10.5");
    assert!(painted(&shell), "\n{}", shell.text());
    // And once more, from the line itself.
    shell.run("source $NOSH_LAB_PLUGIN");
    shell.type_text("cat 10.10.10.5");
    assert!(shell.until(3, painted), "\n{}", shell.text());
    assert!(home.nosh(&["status"]).unwrap().contains("shells 2\n"));
    // What was chosen is still chosen.
    assert_eq!(
        peek(
            &mut shell,
            "[[ -o ksh_arrays && -o aliases ]] && builtin print yes"
        ),
        "yes"
    );
}
