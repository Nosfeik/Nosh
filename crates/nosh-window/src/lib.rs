//! The window of `nosh config`: a terminal with the real prompt, which is
//! edited by hand, and under it what can be turned on and how it looks.
//!
//! - [`layout`] says where everything goes, and [`view`] draws it.
//! - [`stage`] is the prompt in pieces, and [`anim`] what moves.
//! - [`App`] is the window without a screen: pointer, keys and time in, a
//!   picture out. The tests and the pictures use it as it is.
//! - `wayland` and `x11` put it on a screen.
//!
//! No toolkit, and no library of the system: it is one static file, as the
//! rest of nosh.

pub mod anim;
pub mod app;
pub mod calm;
pub mod canvas;
pub mod controls;
pub mod fonts;
pub mod icons;
mod keymap;
pub mod layout;
pub mod look;
mod poll;
mod shadow;
pub mod stage;
pub mod still;
pub mod terminal;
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
