//! The configurator in the terminal, for where there is no screen: a
//! container, an SSH session.
//!
//! Four steps, each with the real prompt in every option. Nothing is written
//! until the last one, and the terminal is left as it was, however it ends.

mod keys;
mod steps;
mod tty;

use nosh_config::{Depth, Mode, Store};
use nosh_preview::Editor;
use nosh_prompt::Canvas;
use std::time::Duration;
use steps::{Next, Steps};
use tty::{Event, Tty};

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
    let background = if talks() { tty.background() } else { None };
    let mode = background.unwrap_or_else(|| store.system_mode());
    let canvas = Canvas {
        logo: nosh_preview::logo(),
        pictures: pictures(),
        ..Canvas::default()
    };
    let mut steps = Steps::new(editor, store, mode, depth(), canvas);
    tty.screen();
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

fn depth() -> Depth {
    let var = |name: &str| std::env::var(name).unwrap_or_default();
    let (term, color) = (var("TERM"), var("COLORTERM"));
    let has = |what: &str| term.contains(what);
    if matches!(color.as_str(), "truecolor" | "24bit") || has("direct") || has("kitty") {
        Depth::True
    } else if has("256") {
        Depth::Ansi256
    } else if term == "linux" {
        Depth::Ansi8
    } else {
        // `TERM=xterm` is what a container says of any terminal, and all of
        // those know the 256.
        Depth::Ansi256
    }
}

/// How long is waited for the rest of a key that starts with escape.
const REST: Duration = Duration::from_millis(50);
