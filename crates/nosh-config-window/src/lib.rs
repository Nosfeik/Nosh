//! Calls the window of the configurator. It is another binary, `nosh-window`,
//! beside this one: a container has no screen, and `nosh` is copied to all of
//! them.

use nosh_config::Mode;
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

/// A window takes some milliseconds to open.
const PATIENCE: Duration = Duration::from_secs(5);

/// Whether there is a screen to open it on, as far as the environment says.
pub fn screen() -> bool {
    ["WAYLAND_DISPLAY", "DISPLAY"]
        .iter()
        .any(|name| std::env::var_os(name).is_some_and(|v| !v.is_empty()))
}

/// Opens the window, which stays open by itself: the shell is free again, to
/// see its prompt change. `false` when it could not be opened, and the wizard
/// in the terminal takes its place. `system` is the theme of the terminal.
pub fn open(system: Option<Mode>) -> bool {
    let Some(binary) = binary().filter(|_| screen()) else {
        return false;
    };
    let mut command = Command::new(binary);
    command.arg("--ready");
    if let Some(mode) = system {
        command.args(["--system", mode.name()]);
    }
    // Its own group: a Ctrl+C in the terminal is not for it.
    command
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let Ok(mut child) = command.spawn() else {
        return false;
    };
    // It says so once it is on the screen; if it ends before, or a compositor
    // that is stuck never answers, there was none.
    let (tell, told) = mpsc::channel();
    let out = child.stdout.take();
    std::thread::spawn(move || {
        let mut line = String::new();
        let read = out.map(|out| BufReader::new(out).read_line(&mut line));
        let _ = tell.send(matches!(read, Some(Ok(_))) && line.trim() == "ready");
    });
    if told.recv_timeout(PATIENCE) == Ok(true) {
        return true;
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

/// Beside `nosh`, wherever it really is.
fn binary() -> Option<PathBuf> {
    let beside = std::env::current_exe().ok()?.with_file_name("nosh-window");
    beside.is_file().then_some(beside)
}
