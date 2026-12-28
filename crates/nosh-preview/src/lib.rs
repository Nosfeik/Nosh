//! What the two configurators share, the window and the wizard:
//!
//! - [`menu`]: what there is to choose, from its description.
//! - [`Editor`]: the settings being changed, written at each change, with
//!   undo.
//! - [`Row`]: the prompt as it is edited by hand, and where each piece of it
//!   is.
//! - [`Preview`]: a piece of terminal with the real prompt and the real
//!   colors of a line, in made-up situations. It asks nothing of the machine
//!   nor of the daemon.

mod editor;
pub mod menu;
mod preview;
mod scenes;
mod stage;
mod world;

pub use editor::{Editor, Trouble};
pub use menu::{Ask, What, in_ours};
pub use preview::{Block, COLORS, Preview, clip};
pub use stage::{Pair, Row, SAMPLE};

use nosh_config::section::Piece;

/// The name of a piece in the language in force.
pub fn title(piece: Piece) -> &'static str {
    in_ours(nosh_prompt::piece::kind(piece).title)
}

use std::path::Path;

/// Where the samples are drawn: with the logo of this machine and in the
/// language in force.
pub fn canvas() -> nosh_prompt::Canvas {
    nosh_prompt::Canvas {
        logo: logo(),
        sample: true,
        english: nosh_spec::Lang::chosen() != nosh_spec::Lang::Es,
        ..nosh_prompt::Canvas::default()
    }
}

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
