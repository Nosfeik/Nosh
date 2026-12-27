//! nosh in a real zsh. Skipped where there is no zsh or no binary built.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod cage;
mod complete;
mod day;
mod engage;
mod highlight;
mod history;
mod install;
mod instant;
mod pick;
mod pieces;
mod prompt;
mod redraw;
mod tools;
mod trouble;
mod wizard;

use nosh_lab::{Home, Shell};

/// A shell ready to type in, or `None` where this cannot be tried.
pub fn shell(home: &Home) -> Option<Shell> {
    let zsh = std::process::Command::new("zsh")
        .arg("--version")
        .output()
        .is_ok();
    if !zsh || nosh_lab::binary().is_none() {
        eprintln!("skipped: no zsh, or `scripts/dev build` was not run");
        return None;
    }
    Some(Shell::start(home).expect("a shell"))
}

/// What a command writes.
pub fn peek(shell: &mut Shell, command: &str) -> String {
    shell.run(command).trim().to_owned()
}
