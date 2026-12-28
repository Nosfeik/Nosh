//! `nosh config --tui` in a real shell: what it shows, what it writes, that it
//! or the window start by themselves the first time and only then, and the
//! terminal as it was when it ends, however it ends.
//!
//! These press Enter only on nosh and on builtins.

use crate::shell;
use nosh_lab::{Home, Modes, Shell, signal};
use std::io::Write;
use std::os::unix::net::UnixListener;
use std::process::Stdio;
use std::time::Duration;

const GHOST: &str = "\u{f165d}";
const BLUE: &str = "#60a5fa";

const UP: &[u8] = b"\x1b[A";
const DOWN: &[u8] = b"\x1b[B";
const RIGHT: &[u8] = b"\x1b[C";
const LEFT: &[u8] = b"\x1b[D";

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

/// Goes down to a row, by its name.
fn to(shell: &mut Shell, name: &str) -> String {
    let mut left = 30;
    loop {
        let text = shell.text();
        let here = |row: &str| row.starts_with(['▌', '|']) && row.contains(name);
        if text.lines().any(here) {
            return text;
        }
        assert!(left > 0, "{name} is not there: {text}");
        left -= 1;
        press(shell, DOWN);
    }
}

/// What the first run writes before anything else.
const LEAST: &str = "\
sign = \"❯\"
icons = \"none\"
pieces = [\"dir\"]
left = [\"dir\"]
right = []
mark = \"none\"
";

#[test]
fn what_is_turned_on_is_in_the_prompt() {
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
    let text = shell.text();
    assert!(
        text.contains("¿Cuál se ve bien?") && text.contains("ASCII"),
        "{text}"
    );
    press(&mut shell, b"1");
    let text = shell.text();
    assert!(text.lines().nth(1).unwrap().contains("~/olmeca/scans ❯ ls"));
    // It has said its background, so that is not asked.
    assert!(!text.contains("Tema"), "{text}");
    to(&mut shell, "IP de la VPN");
    let text = press(&mut shell, b" ");
    assert!(text.lines().nth(1).unwrap().ends_with("10.10.14.7"));
    let text = press(&mut shell, LEFT);
    let line = text.lines().nth(1).unwrap().to_owned();
    assert!(line.contains("vpn 10.10.14.7 ❯ ls"), "{text}");
    to(&mut shell, "Separador");
    press(&mut shell, "λ".as_bytes());
    to(&mut shell, "Renglones");
    let text = press(&mut shell, RIGHT);
    assert!(text.contains("~/olmeca/scans λ vpn 10.10.14.7"), "{text}");
    assert_eq!(settings(&home), None, "nothing is written yet");
    press(&mut shell, b"\r");
    closed(&mut shell);
    let want = "\
rows = \"above\"
joint = \"λ\"
sign = \"❯\"
icons = \"none\"
pieces = [\"dir\", \"vpn\"]
left = [\"dir\", \"vpn\"]
right = []
mark = \"none\"
";
    assert_eq!(settings(&home).as_deref(), Some(want));

    // The screen of before, and the prompt that was chosen, without a word.
    let text = shell.text();
    assert!(text.contains("still here"), "{text}");
    let least = shell.until(5, |s| s.rows().iter().any(|r| r.trim() == "❯"));
    assert!(least, "{}", shell.text());
    assert!(!shell.text().contains(GHOST), "{}", shell.text());
    assert_eq!(shell.look("❯").unwrap().fg, BLUE);
    assert_eq!(modes(&mut shell), before);
    // After a failure, the sign says so.
    shell.type_text("false");
    shell.enter();
    let red = shell.until(5, |s| s.look("❯").is_some_and(|l| l.fg != BLUE));
    assert!(red, "{}", shell.text());
}

const FIRST: &str = "\
source $NOSH_LAB_PLUGIN
(( $+functions[_nosh_first] )) || source ${NOSH_LAB_PLUGIN:h}/lib/first.zsh
";

fn asks(shell: &mut Shell) -> bool {
    shell.until(10, |s| {
        s.screen().alternate_screen() && s.text().contains("esc")
    })
}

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
    assert!(asks(&mut one), "{}", one.text());
    // Another one that opens meanwhile does not ask too.
    let mut two = shell(&home).unwrap();
    two.settle();
    assert!(!two.screen().alternate_screen(), "{}", two.text());
    press(&mut one, b"\x1b");
    closed(&mut one);
    // Who leaves keeps what was seen: the least.
    assert_eq!(settings(&home).as_deref(), Some(LEAST));
    let said = crate::peek(&mut one, "echo here");
    assert_eq!(said, "here");
    let mut three = shell(&home).unwrap();
    three.settle();
    assert!(!three.screen().alternate_screen(), "{}", three.text());
}

/// Nobody is asked when there is nobody to ask, or somebody said no, or it may
/// be a script who opened the terminal.
#[test]
fn it_does_not_ask_where_it_should_not() {
    for (name, value) in [
        ("NOSH_FIRST", "0"),
        ("TERM", "dumb"),
        ("TMUX", "/tmp/tmux-1000/default,4242,0"),
        ("STY", "4242.lab"),
    ] {
        let mut home = home();
        home.set("NOSH_FIRST", "1");
        home.set(name, value);
        home.write(".zshrc", FIRST).unwrap();
        let Some(desk) = Desk::new(&mut home) else {
            return;
        };
        let Some(mut shell) = shell(&home) else {
            return;
        };
        shell.settle();
        assert!(!shell.screen().alternate_screen(), "{name}={value}");
        assert_eq!(settings(&home), None, "{name}={value}");
        assert_eq!(desk.called(&home), None, "{name}={value}");
    }
}

/// A screen of this home alone, which nobody sees: a socket where that of a
/// compositor would be. And beside a copy of `nosh`, a stand-in for the window
/// that only leaves word that it was called.
struct Desk {
    _screen: UnixListener,
}

impl Desk {
    fn new(home: &mut Home) -> Option<Self> {
        let desk = Self::without_window(home)?;
        let does =
            "echo \"called $*\" >> \"$HOME/window\"\nsleep 3\necho closed >> \"$HOME/window\"";
        home.real(&["sleep"]).unwrap();
        home.tool("nosh-window", does).unwrap();
        Some(desk)
    }

    fn without_window(home: &mut Home) -> Option<Self> {
        let bin = home.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::copy(nosh_lab::binary()?, bin.join("nosh")).unwrap();
        home.set("NOSH_BIN", &bin.join("nosh").to_string_lossy());
        home.set("WAYLAND_DISPLAY", "wayland-lab");
        let screen = UnixListener::bind(home.path().join("run/wayland-lab")).unwrap();
        Some(Self { _screen: screen })
    }

    #[allow(clippy::unused_self)]
    fn called(&self, home: &Home) -> Option<String> {
        std::fs::read_to_string(home.path().join("window")).ok()
    }
}

/// The window opens once, and the prompt is there while it does.
#[test]
fn where_there_is_a_screen_the_window_opens() {
    let mut home = home();
    home.set("NOSH_FIRST", "1");
    home.write(".zshrc", FIRST).unwrap();
    let Some(desk) = Desk::new(&mut home) else {
        return;
    };
    let Some(mut one) = shell(&home) else {
        return;
    };
    // The window is still open: it takes three seconds to end.
    let ready = one.until(2, |s| s.text().contains('❯'));
    assert!(ready, "{}", one.text());
    assert!(!one.screen().alternate_screen(), "{}", one.text());
    assert_eq!(crate::peek(&mut one, "echo here"), "here");
    assert_eq!(
        desk.called(&home).as_deref(),
        Some("called \n"),
        "it is open"
    );
    // A Ctrl+C in the terminal is not for it.
    press(&mut one, b"\x03");
    assert_eq!(settings(&home).as_deref(), Some(LEAST));
    let mut two = shell(&home).unwrap();
    two.settle();
    assert_eq!(crate::peek(&mut two, "echo there"), "there");
    let closed = "called \nclosed\n";
    let ended = two.until(6, |_| desk.called(&home).as_deref() == Some(closed));
    assert!(ended, "once, to its end: {:?}", desk.called(&home));
}

/// Far away or in a container there may be a screen, of somebody else: the
/// wizard asks. So it does where the window is not installed, and where nobody
/// answers at the screen the variables say.
#[test]
fn where_the_screen_is_not_ours_the_wizard_asks() {
    enum Where {
        Far(&'static str),
        Boxed,
        NoWindow,
        Nobody,
    }
    for place in [
        Where::Far("SSH_CONNECTION"),
        Where::Far("SSH_TTY"),
        Where::Far("container"),
        Where::Boxed,
        Where::NoWindow,
        Where::Nobody,
    ] {
        let mut home = home();
        home.set("NOSH_FIRST", "1");
        home.write(".zshrc", FIRST).unwrap();
        let desk = match place {
            Where::NoWindow => Desk::without_window(&mut home),
            _ => Desk::new(&mut home),
        };
        let Some(desk) = desk else { return };
        let what = match place {
            Where::Far(name) => {
                home.set(name, "10.10.14.7 50000 10.10.11.42 22");
                name
            }
            // A real one says so in this file, here over a `/run` of its own.
            Where::Boxed => {
                let does = "mount -t tmpfs tmpfs /run && : > /run/.containerenv && exec \"$@\"";
                home.inside = [
                    "unshare",
                    "--map-current-user",
                    "--keep-caps",
                    "--mount",
                    "sh",
                    "-c",
                    does,
                    "sh",
                ]
                .map(str::to_owned)
                .to_vec();
                "/run/.containerenv"
            }
            Where::NoWindow => "without nosh-window",
            Where::Nobody => {
                home.set("WAYLAND_DISPLAY", "nowhere");
                "a screen of nobody"
            }
        };
        let Some(mut shell) = shell(&home) else {
            return;
        };
        assert!(asks(&mut shell), "{what}: {}", shell.text());
        assert_eq!(desk.called(&home), None, "{what}");
        shell.send(b"\x03");
        closed(&mut shell);
        assert_eq!(settings(&home).as_deref(), Some(LEAST), "{what}");
    }
}

/// Without anybody before it, neither of them, and it is left for later.
#[test]
fn a_shell_of_a_script_opens_nothing() {
    let mut home = home();
    home.set("NOSH_FIRST", "1");
    home.write(".zshrc", FIRST).unwrap();
    let Some(desk) = Desk::new(&mut home) else {
        return;
    };
    for args in [&["-c", "echo ran"][..], &["-i", "-c", "echo ran"]] {
        let output = home.program("zsh").unwrap().args(args).output().unwrap();
        assert!(String::from_utf8_lossy(&output.stdout).contains("ran"));
    }
    // With its lines written by another program, and no terminal.
    let mut child = home
        .program("zsh")
        .unwrap()
        .arg("-i")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"echo ran\nexit\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(String::from_utf8_lossy(&output.stdout).contains("ran"));
    assert_eq!(desk.called(&home), None);
    assert_eq!(settings(&home), None);
}

#[test]
fn it_can_be_left_at_any_time() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    let before = modes(&mut shell);
    // Ctrl+C, Escape and signals, with something already chosen.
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
        press(&mut shell, b"1");
        press(&mut shell, DOWN);
        press(&mut shell, b" ");
        let last = match last {
            Last::Key(key) => {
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
    press(&mut shell, b"1");
    for (rows, columns) in [(24, 80), (10, 40), (6, 20), (30, 160)] {
        shell.resize(rows, columns);
        shell.quiet(Duration::from_millis(100));
        for name in ["Hora", "Renglones"] {
            let text = to(&mut shell, name);
            assert!(
                text.contains("esc") || columns < 40,
                "{rows}x{columns}: {text}"
            );
        }
        for _ in 0..20 {
            shell.send(UP);
        }
        shell.quiet(Duration::from_millis(100));
        assert!(
            to(&mut shell, "Carpeta").contains("[x]"),
            "{rows}x{columns}"
        );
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
        if term != "linux" {
            press(&mut shell, b"4");
        }
        let text = shell.text();
        assert!(text.contains("[x] Carpeta"), "{term}: {text}");
        let line = text.lines().nth(1).unwrap_or_default();
        assert!(line.contains("~/olmeca/scans > ls"), "{term}: {text}");
        assert_eq!(text.contains("Tema"), background.is_none(), "{term}");
        press(&mut shell, b"\x1b");
        closed(&mut shell);
        assert_eq!(settings(&home), None, "it was left");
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
