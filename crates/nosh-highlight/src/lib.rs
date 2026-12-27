//! Paints a command line: a line in, regions with their kind out.
//!
//! 1. `nosh-line` reads the line.
//! 2. [`paint`] walks it and paints what the shell itself gives meaning to:
//!    commands, quotes, variables, signs. The options and arguments go by the
//!    spec of their tool (`nosh-spec`), or by `habits`; a line inside a line
//!    (`sh -c`, `ssh`, `find -exec`) is painted as one.
//! 3. The values are shown to the [`classify::CLASSIFIERS`], in order, and
//!    the first that knows one paints it: addresses, URLs, hashes, paths...
//!
//! **A line that is right never looks wrong.** What earlier commands may have
//! changed counts (`place`), and what is half written waits.
//!
//! What is painted later covers what was there. [`World`] answers what only
//! the machine knows (does this command exist?), so the tests need none.

pub mod classify;
mod command;
mod habits;
mod inside;
mod paint;
mod place;
mod regions;
mod service;
mod vars;
mod world;

pub use classify::{Mark, Subject};
pub use paint::{Painted, paint};
pub use regions::{Kind, Region, Regions, trim, zsh_lines};
pub use service::HighlightService;
pub use world::{InScope, Named, PathKind, ShellWorld, VarState, World};

/// Where a line starts, for the tests of the classifiers.
#[doc(hidden)]
pub fn place() -> place::Place {
    place::Place::default()
}
