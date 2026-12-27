//! A real, interactive zsh in a pseudo-terminal of its own, with a home made
//! for the occasion: never the one of whoever runs this.
//!
//! ```no_run
//! use nosh_lab::{Home, Shell};
//! let home = Home::like_yours().unwrap();
//! let mut shell = Shell::start(&home).unwrap();
//! shell.type_text("nmap 10.10.10.5");
//! shell.settle();
//! assert_eq!(shell.look("nmap").unwrap().fg, "#86dfa5");
//! ```

pub mod bench;
pub mod bench_pick;
pub mod bench_prompt;
pub mod bench_start;
pub mod bench_whole;
mod cage;
mod home;
mod modes;
mod picture;
mod pty;
mod shell;
pub mod tab;
pub mod tools;

pub use cage::HARMLESS;
pub use home::Home;
pub use libc::{SIGCONT, SIGKILL, SIGSTOP};
pub use modes::Modes;
pub use picture::{Look, Picture, Scene};
pub use pty::{Pty, signal};
pub use shell::{Shell, Style};

use std::path::PathBuf;

/// Keys as `bindkey` writes them: `^T`, `\\e` for Escape (and Alt).
pub fn keys(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '^' => match chars.next() {
                Some('?') => out.push(0x7f),
                Some(c) => out.push(c.to_ascii_uppercase() as u8 & 0x1f),
                None => out.push(b'^'),
            },
            '\\' => match chars.next() {
                Some('e') => out.push(0x1b),
                Some(c) => out.extend(c.to_string().bytes()),
                None => out.push(b'\\'),
            },
            c => out.extend(c.to_string().bytes()),
        }
    }
    out
}

/// The repository.
pub fn repo() -> PathBuf {
    std::env::var_os("NOSH_REPO").map_or_else(
        || {
            let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
            here.ancestors().nth(2).map_or(here.clone(), Into::into)
        },
        PathBuf::from,
    )
}

/// The `nosh` to try: `$NOSH_LAB_BIN`, else the newest one built here.
pub fn binary() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("NOSH_LAB_BIN") {
        return Some(PathBuf::from(path));
    }
    let target = repo().join("target/x86_64-unknown-linux-gnu");
    ["release/nosh", "debug/nosh"]
        .iter()
        .map(|b| target.join(b))
        .filter_map(|b| Some((std::fs::metadata(&b).ok()?.modified().ok()?, b)))
        .max()
        .map(|(_, b)| b)
}
