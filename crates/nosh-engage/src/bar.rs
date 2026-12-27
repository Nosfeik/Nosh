//! nosbar, the desktop's bar: it shows the target too, when it is there.

use crate::folder::expand;
use crate::target::Target;
use std::process::{Command, Stdio};

/// Tells it, and does not wait. Without it (a container), nothing happens.
pub fn tell(program: &str, target: Option<&Target>) {
    let Some(program) = expand(program).filter(|p| p.is_file()) else {
        return;
    };
    let mut command = Command::new(program);
    match target {
        // It takes one machine: a network or a range is not one.
        Some(target) => command.args(["target", "set", &target.host]),
        None => command.args(["target", "clear"]),
    };
    let _ = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}
