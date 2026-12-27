//! The fuzzy picker drawn in the terminal, what it lists, and the index of
//! files behind it.
//!
//! - [`ui`]: the picker. It draws and listens to the keys, and waits for
//!   nobody: [`engine`] searches in another thread.
//! - [`source`]: what a list has to know how to do. [`list`] is one in memory,
//!   which can be searched while it is filled; [`files`] is the disk.
//! - [`fuzzy`] and [`query`]: what was typed, and how well a text matches.
//! - [`index`]: every name of the disk in one file, always at hand.
//! - [`wordlists`], [`simple`]: the lists themselves.
//! - [`service`]: what the daemon does for all of this, which is little.

mod cli;
mod disk;
mod engine;
mod files;
mod fold;
mod fuzzy;
mod index;
mod list;
mod place;
mod preview;
mod query;
mod service;
mod simple;
mod source;
mod ui;
mod visits;
mod wordlists;
mod words;

pub use service::PickService;

use std::process::ExitCode;

/// `nosh pick|locate ...`
pub fn cli(args: &[String]) -> ExitCode {
    cli::main(args)
}
