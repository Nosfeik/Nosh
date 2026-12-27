//! `nosh config --tui` in a real shell: what it asks, what it writes, that it
//! starts by itself the first time and only then, and the terminal as it was
//! when it ends, however it ends.
//!
//! These press Enter only on nosh and on builtins.

use crate::shell;
use nosh_lab::{Home, Modes, Shell, signal};
use std::time::Duration;

const GHOST: &str = "\u{f165d}";
const BLUE: &str = "#60a5fa";

const UP: &[u8] = b"\x1b[A";
const DOWN: &[u8] = b"\x1b[B";

fn home() -> Home {
    let mut home = Home::empty().unwrap();
    home.write(".zshrc", "source $NOSH_LAB_PLUGIN\n").unwrap();
    home.background = Some("rgb:1616/1818/1d1d".to_owned());
    home
}

/// How a program finds the terminal.
fn modes(shell: &mut Shell) -> Modes {
    let modes = shell.modes().unwrap();
    assert!(modes.usual(), "{modes:?}");
    modes
}

fn start(shell: &mut Shell, command: &str) {
    shell.type_text(command);
    shell.send(b"\r");
    let open = shell.until(10, |s| {
        s.screen().alternate_screen() && s.text().contains("esc")
    });
    assert!(open, "{}", shell.text());
    shell.settle();
}

/// A key, and the screen after it.
fn press(shell: &mut Shell, key: &[u8]) -> String {
    shell.send(key);
    shell.quiet(Duration::from_millis(80));
    shell.text()
}

fn closed(shell: &mut Shell) {
    let closed = shell.until(10, |s| !s.screen().alternate_screen());
    assert!(closed, "{}", shell.text());
    shell.quiet(Duration::from_millis(150));
    assert!(!shell.screen().hide_cursor());
}

fn settings(home: &Home) -> Option<String> {
    std::fs::read_to_string(home.path().join(".config/nosh/config.toml")).ok()
}

/// Takes what there is until a question, by its title.
fn until(shell: &mut Shell, title: &str) -> String {
    let mut left = 30;
    loop {
        let text = shell.text();
        if text.lines().nth(2).unwrap_or_default().trim() == title {
            return text;
        }
        assert!(left > 0, "{title} is not asked: {text}");
        left -= 1;
        press(shell, b"\r");
    }
}

#[test]
fn a_key_for_each_question_and_the_prompt_is_another() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    let before = modes(&mut shell);
    shell.type_text("echo still here");
    shell.enter();
    start(&mut shell, "$NOSH_BIN config --tui");
    assert!(!shell.text().contains("still here"));
    assert!(shell.screen().hide_cursor());

    // First, what the font has: this terminal does not say its name.
    let text = until(&mut shell, "¿Cuál se ve bien?");
    assert!(
        text.contains("ASCII") && text.contains("10.10.11.42"),
        "{text}"
    );
    press(&mut shell, b"1");
    // It has said its background, so that is not asked.
    let text = until(&mut shell, "Forma");
    assert!(
        text.contains("2  De lado") && text.contains("~/htb"),
        "{text}"
    );
    press(&mut shell, DOWN);
    press(&mut shell, DOWN);
    press(&mut shell, UP);
    assert_eq!(settings(&home), None, "nothing is written yet");
    press(&mut shell, b"3");
    until(&mut shell, "Piezas");
    press(&mut shell, b"2");
    until(&mut shell, "Acento");
    press(&mut shell, b"4");
    until(&mut shell, "Pasado");
    // Back, and forward again: what was chosen is still marked.
    press(&mut shell, b"2");
    press(&mut shell, b"\x1b");
    press(&mut shell, b"\r");
    let text = until(&mut shell, "Así queda");
    assert!(text.contains("•"), "{text}");
    press(&mut shell, b"\r");
    closed(&mut shell);
    let want = "\
accent = \"blue\"
layout = \"above\"
left = [\"machine\", \"dir\", \"vpn\", \"git\"]
right = [\"result\", \"target\"]
past = \"dot\"
";
    assert_eq!(settings(&home).as_deref(), Some(want));

    // The screen of before, and the prompt that was chosen, without a word.
    let text = shell.text();
    assert!(text.contains("still here"), "{text}");
    let band = shell.until(5, |s| {
        s.rows().iter().rev().take(2).any(|r| r.contains(GHOST))
    });
    assert!(band, "{}", shell.text());
    assert_eq!(shell.look(GHOST).unwrap().fg, BLUE);
    assert_eq!(modes(&mut shell), before);
}

const FIRST: &str = "\
source $NOSH_LAB_PLUGIN
(( $+functions[_nosh_first] )) || source ${NOSH_LAB_PLUGIN:h}/lib/first.zsh
";

/// The first terminal without settings asks by itself; after it, whatever was
/// done, none does.
#[test]
fn the_first_terminal_asks_and_only_the_first() {
    let mut home = home();
    home.set("NOSH_FIRST", "1");
    home.write(".zshrc", FIRST).unwrap();
    let Some(mut one) = shell(&home) else {
        return;
    };
    let open = one.until(10, |s| {
        s.screen().alternate_screen() && s.text().contains("esc")
    });
    assert!(open, "{}", one.text());
    // Another one that opens meanwhile does not ask too.
    let mut two = shell(&home).unwrap();
    two.settle();
    assert!(!two.screen().alternate_screen(), "{}", two.text());
    press(&mut one, b"q");
    closed(&mut one);
    assert_eq!(settings(&home).as_deref(), Some(""));
    let said = crate::peek(&mut one, "echo here");
    assert_eq!(said, "here");
    let mut three = shell(&home).unwrap();
    three.settle();
    assert!(!three.screen().alternate_screen(), "{}", three.text());
}

/// Nobody is asked when there is nobody to ask, or somebody said no.
#[test]
fn it_does_not_ask_where_it_should_not() {
    for (name, value) in [("NOSH_FIRST", "0"), ("TERM", "dumb")] {
        let mut home = home();
        home.set("NOSH_FIRST", "1");
        home.set(name, value);
        home.write(".zshrc", FIRST).unwrap();
        let Some(mut shell) = shell(&home) else {
            return;
        };
        shell.settle();
        assert!(!shell.screen().alternate_screen(), "{name}={value}");
        assert_eq!(settings(&home), None, "{name}={value}");
    }
}

#[test]
fn it_can_be_left_at_any_time() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    let before = modes(&mut shell);
    // Ctrl+C in any step, Escape in the first one, and signals.
    enum Last {
        Key(&'static [u8]),
        Signal(i32),
    }
    const TERM: i32 = 15;
    const HUP: i32 = 1;
    const INT: i32 = 2;
    for (command, last) in [
        ("$NOSH_BIN config --tui", Last::Key(b"\x03")),
        ("$NOSH_BIN config --tty", Last::Key(b"\x1b")),
        ("$NOSH_BIN config --tui", Last::Signal(TERM)),
        ("$NOSH_BIN config --tui", Last::Signal(HUP)),
        ("$NOSH_BIN config --tui", Last::Signal(INT)),
    ] {
        start(&mut shell, command);
        press(&mut shell, DOWN);
        let last = match last {
            Last::Key(key) => {
                if key == b"\x03" {
                    press(&mut shell, b"\r");
                }
                shell.send(key);
                key[0].into()
            }
            Last::Signal(number) => {
                signal(shell.running("--tui").unwrap(), number);
                number
            }
        };
        closed(&mut shell);
        assert_eq!(settings(&home), None, "{command}, {last}");
        assert_eq!(modes(&mut shell), before, "{command}, {last}");
    }
}

#[test]
fn it_goes_with_the_size_of_the_terminal() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    start(&mut shell, "$NOSH_BIN config --tui");
    for (rows, columns) in [(24, 80), (10, 40), (6, 20), (30, 160)] {
        shell.resize(rows, columns);
        shell.quiet(Duration::from_millis(100));
        for _ in 0..3 {
            press(&mut shell, DOWN);
        }
        let text = shell.text();
        assert!(text.contains("▌ 4  "), "{rows}x{columns}: {text}");
        for _ in 0..3 {
            press(&mut shell, UP);
        }
        assert!(shell.text().contains("▌ 1  "), "{rows}x{columns}");
    }
    shell.send(b"\x03");
    closed(&mut shell);
}

/// In a container the terminal says little of itself, and it still works.
#[test]
fn it_works_where_there_is_little() {
    for (term, background) in [
        ("xterm", None),
        ("linux", None),
        ("xterm-256color", Some("rgb:ffff/ffff/ffff")),
    ] {
        let mut home = home();
        home.background = background.map(str::to_owned);
        home.set("TERM", term).set("COLORTERM", "");
        let Some(mut shell) = shell(&home) else {
            return;
        };
        start(&mut shell, "$NOSH_BIN config --tui");
        let text = shell.text();
        // The console has no drawings, and that is not asked.
        assert_eq!(text.contains("¿Cuál"), term != "linux", "{term}: {text}");
        assert_eq!(text.contains(GHOST), term != "linux", "{term}: {text}");
        for _ in 0..30 {
            if !shell.screen().alternate_screen() {
                break;
            }
            press(&mut shell, b"\r");
        }
        closed(&mut shell);
        assert_eq!(settings(&home), None, "nothing was changed");
    }
}

/// The variable is there and the screen is not: as with `sudo -u`, or a
/// session that ended.
#[test]
fn it_takes_the_place_of_the_window_where_there_is_no_screen() {
    for name in ["WAYLAND_DISPLAY", "DISPLAY"] {
        let mut home = home();
        home.set(
            name,
            if name == "DISPLAY" {
                ":4099"
            } else {
                "nowhere"
            },
        );
        let Some(mut shell) = shell(&home) else {
            return;
        };
        start(&mut shell, "$NOSH_BIN config");
        shell.send(b"\x03");
        closed(&mut shell);
    }
}

#[test]
fn everything_goes_back() {
    let home = home();
    let text = "# Mine.\naccent = \"blue\"\nslow = 3\n\n[styles]\nip = \"error\"\n";
    home.write(".config/nosh/config.toml", text).unwrap();
    home.nosh(&["config", "--reset"]).unwrap();
    let want = "# Mine.\n\n[styles]\nip = \"error\"\n";
    assert_eq!(settings(&home).as_deref(), Some(want));
}
