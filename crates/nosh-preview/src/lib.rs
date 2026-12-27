//! What the two configurators share, the window and the wizard:
//!
//! - [`Editor`]: the settings being changed, written at each change, with
//!   undo.
//! - [`Preview`]: a piece of terminal with the real prompt and the real
//!   colors of a line, in made-up situations. It asks nothing of the machine
//!   nor of the daemon.

mod editor;
mod preview;
mod scenes;
mod words;
mod world;

pub use editor::{ACCENTS, Editor, Page, Trouble, arrange};
pub use preview::Preview;
pub use words::say;

use std::path::Path;

/// The logo of the distribution this runs in.
pub fn logo() -> char {
    let id = ["/etc/os-release", "/usr/lib/os-release"]
        .iter()
        .find_map(|p| std::fs::read_to_string(Path::new(p)).ok())
        .and_then(|text| {
            let id = text.lines().find_map(|l| l.strip_prefix("ID="))?;
            Some(id.trim_matches(['"', '\'']).to_owned())
        });
    nosh_prompt::facts::logo(id.as_deref().unwrap_or_default())
}
