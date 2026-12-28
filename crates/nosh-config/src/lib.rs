//! nosh's settings: one file, `~/.config/nosh/config.toml`, read by the
//! daemon and shared as a typed [`Config`] by the highlighter, the prompt,
//! the pickers and the configurator.
//!
//! - [`Config`] is the model. Each feature owns one section, in its own file
//!   under `section/`; adding one is a struct, its [`Section`] and a field.
//! - [`File`] is the file on disk: it is edited in place, so comments, order
//!   and the keys nosh does not know stay when the configurator saves.
//! - [`Palette`] works out the colors from the accent and the theme, as the
//!   design says; [`Theme`] gives each of the [`KINDS`] its style.

mod choose;
mod color;
pub mod describe;
mod file;
mod icons;
mod palette;
pub mod scheme;
pub mod section;
mod style;
mod theme;

pub use color::{Oklch, Rgb};
pub use file::{File, Problem, Store, path};
pub use icons::Icons;
pub use palette::{Accent, ErrorHue, Mine, Mode, Palette, Token};
pub use section::{Config, Section};
pub use style::{Color, Depth, Style};
pub use theme::{KINDS, KindInfo, Theme};
