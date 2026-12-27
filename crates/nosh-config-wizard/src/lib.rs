//! The configurator in the terminal, for where there is no screen: a
//! container, an SSH session.
//!
//! It asks what the description of the settings has, in its order, and each
//! answer is a number and a drawing of the real prompt. What the terminal says
//! by itself is not asked, nor what would change nothing. Nothing is written
//! until the end, and the terminal is left as it was, however it ends.

mod keys;
mod steps;
mod tty;

use nosh_config::{Depth, Mode, Store};
use nosh_preview::Editor;
use nosh_prompt::Canvas;
use std::time::Duration;
use steps::{Known, Next, Steps};
use tty::{Answers, Event, Tty};

/// Whether the terminal this runs in is dark or light, as it says itself.
/// `None` where there is no terminal, or it does not say.
pub fn background() -> Option<Mode> {
    if !talks() {
        return None;
    }
    Tty::open()?.background()
}

/// Asks its questions and writes the answers. `false` when it was left
/// before the end, or there is no terminal to ask in.
pub fn ask(editor: &mut Editor, store: &Store) -> bool {
    if std::env::var("TERM").is_ok_and(|t| t == "dumb") {
        return false;
    }
    let Some(mut tty) = Tty::open() else {
        return false;
    };
    tty.screen();
    let answers = if talks() {
        tty.answers()
    } else {
        Answers::default()
    };
    let known = Known {
        background: answers.background.is_some(),
        // The console of Linux has none of them, and nosh knows.
        font: answers.drawings || !pictures(),
        ascii: answers.utf8 == Some(false) || answers.utf8.is_none() && !utf8(),
    };
    let mode = answers.background.unwrap_or_else(|| store.system_mode());
    let canvas = Canvas {
        pictures: pictures(),
        ..nosh_preview::canvas()
    };
    let mut steps = Steps::new(editor, store, known, mode, depth(), canvas);
    loop {
        let (columns, rows) = tty.size();
        tty.show(&steps.rows(columns, rows));
        match tty.event(None) {
            Event::Keys(bytes) => {
                for key in keys::read(&bytes) {
                    match steps.press(key) {
                        Next::Stay => {}
                        Next::Left => return false,
                        Next::Done => {
                            // First the terminal as it was: writing the file
                            // makes the shells draw their prompt again.
                            drop(tty);
                            return steps.write(editor);
                        }
                    }
                }
            }
            Event::Resized => {}
            Event::Quit => return false,
        }
    }
}

/// The console of Linux and the like do not answer questions.
fn talks() -> bool {
    let term = std::env::var("TERM").unwrap_or_default();
    !term.is_empty()
        && !["linux", "dumb", "vt", "eterm"]
            .iter()
            .any(|t| term.starts_with(t))
}

/// The console of Linux has neither the drawings nor the arrows.
fn pictures() -> bool {
    std::env::var("TERM").is_ok_and(|t| t != "linux")
}

/// Whether the shell writes in UTF-8, for a terminal that says nothing.
fn utf8() -> bool {
    let set = ["LC_ALL", "LC_CTYPE", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()));
    // A container says nothing at all, and its terminal is that of outside.
    set.is_none_or(|v| {
        let v = v.to_lowercase();
        v.contains("utf") || matches!(v.as_str(), "c" | "posix")
    })
}

fn depth() -> Depth {
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    let (term, color) = (var("TERM"), var("COLORTERM"));
    let has = |what: &str| term.contains(what);
    // As the plugin does: no xterm of today has so few as it says.
    let many = has("direct") || has("kitty") || term.starts_with("xterm");
    if many || matches!(color.as_str(), "truecolor" | "24bit") {
        Depth::True
    } else if has("256") {
        Depth::Ansi256
    } else if term == "linux" {
        Depth::Ansi8
    } else {
        // All of those of today know the 256.
        Depth::Ansi256
    }
}

/// How long is waited for the rest of a key that starts with escape.
const REST: Duration = Duration::from_millis(50);
