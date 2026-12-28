//! `lsd`, `bat` and `LS_COLORS` in nosh's palette.
//!
//! - [`Wear`] says the style of each part of a listing and of each role of a
//!   file, from the theme in force: the same one the command line has, so that
//!   a string is a string in both.
//! - [`lsd`] and [`bat`] write it as each program wants it; [`Service`] keeps
//!   those files in nosh's cache and tells each shell where they are. Your own
//!   files of those programs are read, to change nothing else of what you
//!   have, and never written.
//! - [`list`], [`tree`] and [`file`] draw the same without running anything,
//!   for the menu and for the pickers.

pub mod bat;
mod code;
mod draw;
pub mod lsd;
mod service;
mod wear;
mod yaml;

pub use code::{Lang, paint};
pub use draw::{
    Around, Entry, FOLDER, INSIDE, JSON, Line, SCRIPT, Sample, Yours, file, list, names, shown,
    tree, width,
};
pub use service::ToolsService as Service;
pub use wear::{Detail, Role, Wear, What};
