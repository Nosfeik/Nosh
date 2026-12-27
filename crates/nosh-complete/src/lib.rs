//! What can come next in the line: sub-commands, options, values, and whole
//! command lines with holes.
//!
//! - [`offer`]: a word of a command and what can go in its place, by the spec
//!   of the command (`nosh-spec`) and what [`World`] knows of this machine.
//! - [`fill`]: a template with the holes that can be known already filled.
//! - [`CompleteService`]: both, for zsh (`zsh/lib/complete.zsh`).

mod answer;
mod cli;
mod fill;
mod hashes;
mod offer;
mod request;
mod service;
mod values;
mod world;

pub use answer::{Answer, Group, Item, Set, Suffix, What};
pub use cli::{cli, templates_cli};
pub use fill::{Filled, Spot, fill};
pub use offer::offer;
pub use request::Request;
pub use service::CompleteService;
pub use world::{Host, World};
