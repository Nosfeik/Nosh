//! The engagement: targets, variables, the log of commands, and what of a
//! line can be kept in the history.
//!
//! The files under `~/.local/share/nosh/engagements` are the truth
//! ([`folder`]). The commands (`nosh eng`, `target`, `log`, `note`) change
//! them; the daemon reads them, holds what is in force ([`current`]) and tells
//! every shell, which exports the variables.

pub mod folder;
pub mod redact;
pub mod target;
pub mod time;

mod bar;
mod cli;
mod current;
mod export;
mod keeper;
mod line;
pub mod log;
mod number;
mod say;
mod service;
mod tunnel;

pub use cli::cli;
pub use current::Current;
pub use service::EngageService;
pub use target::{Scope, Target};

use std::sync::Arc;

/// What is in force, for the other features of the daemon. It is in memory:
/// ask it each time instead of keeping a copy.
pub fn current() -> Arc<Current> {
    keeper::keeper().current()
}
