//! The window of `nosh config`: the parts at the left, over the rest a terminal
//! with the real prompt, and under it what the part has to choose, made from
//! the description of the settings and of the pieces.
//!
//! - [`layout`] says where everything goes, and [`view`] draws it.
//! - [`App`] is the window without a screen: pointer and keys in, a picture
//!   out. The tests and the pictures use it as it is.
//! - `wayland` and `x11` put it on a screen.
//!
//! No toolkit, and no library of the system: it is one static file, as the
//! rest of nosh.

pub mod app;
pub mod canvas;
pub mod fonts;
pub mod icons;
mod keymap;
pub mod layout;
pub mod look;
mod poll;
mod shadow;
pub mod still;
mod terminal;
mod view;
mod watch;
mod wayland;
mod x11;

pub use app::{App, Key, Mods, Reply};
pub use view::Frame;

/// Opens the window where there is a screen, and stays until it is closed.
/// Wayland first, and X11 where there is only that.
pub fn open(app: App, ready: impl FnOnce()) -> Result<(), String> {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    if set("WAYLAND_DISPLAY") || set("WAYLAND_SOCKET") {
        match wayland::connect() {
            Ok(connection) => return wayland::run(&connection, app, ready),
            Err(reason) if !set("DISPLAY") => return Err(reason),
            Err(_) => {}
        }
    }
    if set("DISPLAY") {
        return x11::run(app, ready).map_err(|e| e.to_string());
    }
    Err("no screen".to_owned())
}
