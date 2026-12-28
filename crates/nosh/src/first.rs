//! The first terminal of somebody without settings.
//!
//! Where there is a screen and the window is installed, the window opens on
//! its own and the shell goes on to its prompt at once. Where there is not
//! (far away, in a container, for root), the wizard asks in the terminal. In
//! both it starts from the least a prompt says, which is written before
//! anything opens: what is seen under the window is what is in the window, and
//! whoever leaves without touching anything keeps it.

use nosh_config::{File, describe};
use nosh_preview::Editor;
use std::ffi::OsStr;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

/// Once: with a file of settings there, even an empty one, nothing opens.
pub fn run(path: &Path) -> ExitCode {
    let window = window();
    // Without a window nor room to ask, the next terminal does.
    if window.is_none() && !nosh_config_wizard::fits() {
        return ExitCode::SUCCESS;
    }
    if !begin(path) || window.is_some_and(|binary| open(&binary)) {
        return ExitCode::SUCCESS;
    }
    super::config::edit(path, false)
}

/// Writes the settings to start from. Whoever makes the file is the one that
/// goes on: of two terminals that open together, only one.
fn begin(path: &Path) -> bool {
    if let Some(folder) = path.parent() {
        let _ = std::fs::create_dir_all(folder);
    }
    if std::fs::File::create_new(path).is_err() {
        return false;
    }
    if let Ok(file) = File::open(path) {
        Editor::new(file).choose(describe::minimal);
    }
    true
}

/// The window, if there is a screen here for it and somebody before it.
fn window() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).is_some_and(|v| !v.is_empty());
    // The screen may even be that of another machine.
    let far = ["SSH_CONNECTION", "SSH_CLIENT", "SSH_TTY"];
    // Some share the screen of outside, and it is not theirs.
    let boxed = set("container") || nosh_prompt::boxed();
    // SAFETY: it only reads a number.
    let root = unsafe { libc::geteuid() } == 0;
    if far.into_iter().any(set) || boxed || root {
        return None;
    }
    let beside = std::env::current_exe().ok()?.with_file_name("nosh-window");
    (beside.is_file() && screen()).then_some(beside)
}

/// Somebody answers where the variables say that the screen is: they stay
/// there after a session ends, and go along with `su`.
fn screen() -> bool {
    let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let wayland =
        var("WAYLAND_DISPLAY").and_then(|name| wayland(&name, var("XDG_RUNTIME_DIR").as_deref()));
    if wayland.is_some_and(|socket| UnixStream::connect(socket).is_ok()) {
        return true;
    }
    let Some(number) = var("DISPLAY").and_then(|name| x11(&name)) else {
        return false;
    };
    let socket = format!("/tmp/.X11-unix/X{number}");
    let hidden = SocketAddr::from_abstract_name(socket.as_bytes());
    UnixStream::connect(&socket).is_ok()
        || hidden.is_ok_and(|address| UnixStream::connect_addr(&address).is_ok())
}

fn wayland(name: &OsStr, folder: Option<&OsStr>) -> Option<PathBuf> {
    let name = Path::new(name);
    match (name.is_absolute(), folder) {
        (true, _) => Some(name.to_owned()),
        (false, Some(folder)) => Some(Path::new(folder).join(name)),
        (false, None) => None,
    }
}

/// The number of a screen of this machine: `:0`, `:1.0`, `unix:0`. One with
/// the name of a host is of another, or comes through SSH.
fn x11(name: &OsStr) -> Option<u32> {
    let (host, screen) = name.to_str()?.split_once(':')?;
    let number = screen.split('.').next()?;
    matches!(host, "" | "unix")
        .then(|| number.parse().ok())
        .flatten()
}

/// Opens it and does not wait: nobody has asked for it, and somebody may be
/// writing already. In its own group, so that a Ctrl+C is not for it.
fn open(binary: &Path) -> bool {
    let mut command = Command::new(binary);
    command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command.spawn().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_the_screen_is() {
        for (name, number) in [
            (":0", Some(0)),
            (":1.0", Some(1)),
            ("unix:12.1", Some(12)),
            ("localhost:10.0", None),
            ("web01:0", None),
            ("", None),
            (":", None),
        ] {
            assert_eq!(x11(OsStr::new(name)), number, "{name}");
        }
        let of =
            |name: &str, folder: Option<&str>| wayland(OsStr::new(name), folder.map(OsStr::new));
        assert_eq!(
            of("wayland-0", Some("/run/user/1000")),
            Some("/run/user/1000/wayland-0".into())
        );
        assert_eq!(of("/tmp/w", None), Some("/tmp/w".into()));
        assert_eq!(of("wayland-0", None), None);
    }
}
