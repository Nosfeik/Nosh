//! The machine of the preview: nothing in it is looked up. What its lines
//! name exists, but for what is there to be seen wrong.

use nosh_highlight::{Named, PathKind, VarState, World};
use nosh_spec::{Known, Oracle, Reader, Specs, ValueKind};
use std::net::IpAddr;

pub const TARGET: &str = "10.10.11.42";
pub const MINE: &str = "10.10.14.7";

pub struct MadeUp;

/// The files that the lines are about to write.
const NEW: &[&str] = &["web", "full", "api.txt", "salida.txt", "smb.txt"];

impl World for MadeUp {
    fn named(&self, command: &str) -> Named {
        match command {
            "gobster" => Named::Nothing,
            "ll" => Named::Alias,
            "target" => Named::Program,
            _ => Named::Program,
        }
    }

    fn is_global_alias(&self, _word: &str) -> bool {
        false
    }

    fn path(&self, path: &str) -> PathKind {
        if path.contains("/wordlist/") {
            PathKind::Missing
        } else if NEW.contains(&path) {
            PathKind::New
        } else if path.ends_with('/') || path == "scans" {
            PathKind::Dir
        } else if path.contains(['/', '.']) || path == "hosts" {
            PathKind::File
        } else {
            PathKind::Missing
        }
    }

    fn var(&self, name: &str) -> VarState {
        VarState::Set(match name {
            "TARGET" => Some(TARGET.to_owned()),
            "LHOST" => Some(MINE.to_owned()),
            _ => None,
        })
    }

    fn is_program(&self, command: &str) -> bool {
        self.named(command) == Named::Program
    }

    fn alias(&self, _name: &str) -> Option<&str> {
        None
    }

    fn has_cdpath(&self) -> bool {
        false
    }

    fn is_interface(&self, name: &str) -> bool {
        name == "tun0"
    }

    /// As in the drawings of the design: one network is out of it.
    fn in_scope(&self, host: &str) -> Option<bool> {
        Some(!host.starts_with("10.10.12."))
    }

    fn is_mine(&self, address: IpAddr) -> bool {
        MINE.parse() == Ok(address)
    }
}

/// What nosh knows of the tools. The one whose name is wrong is read as the
/// one it was going to be, so that a line can show all that can be wrong.
pub struct Options;

fn meant(tool: &str) -> &str {
    if tool == "gobster" { "gobuster" } else { tool }
}

impl Oracle for Options {
    fn option(&self, tool: &str, before: &[&str], option: &str) -> Known {
        Specs.option(meant(tool), before, option)
    }

    fn argument(&self, tool: &str, index: usize) -> ValueKind {
        Specs.argument(meant(tool), index)
    }

    fn reader(&self, tool: &str) -> Option<Reader> {
        Specs.reader(meant(tool))
    }
}
