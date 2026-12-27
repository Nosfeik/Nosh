//! A command line in, the regions and their kinds out.

#![allow(clippy::expect_used, clippy::unwrap_used)]

mod hard;
mod inside;
mod look;
mod right;
mod session;
mod shell;
mod specs;
mod targets;
mod values;

use nosh_highlight::{Named, Painted, PathKind, VarState, World, paint};
use nosh_line::Options;
use nosh_spec::Specs;
use std::collections::HashMap;
use std::net::IpAddr;

/// A machine with a few commands, files and variables.
pub struct Fake;

const PROGRAMS: &[&str] = &[
    "nmap",
    "ffuf",
    "hashcat",
    "curl",
    "sudo",
    "nxc",
    "cat",
    "tee",
    "jq",
    "ssh",
    "python3",
    "env",
    "john",
    "smbclient",
    "grep",
    "hydra",
    "proxychains4",
    "impacket-secretsdump",
    "scp",
    "adb",
];
const ALIASES: &[(&str, &str)] = &[
    ("ll", "ls -l"),
    ("scan", "sudo nmap -sV"),
    ("smb", "nxc smb"),
];
const FILES: &[&str] = &[
    "notes",
    "hashes.txt",
    "users.txt",
    "rockyou.txt",
    "/etc/hosts",
    "/dev/null",
    "/usr/share/wordlists/rockyou.txt",
    "./run.sh",
    "foo.com",
];
const DIRS: &[&str] = &[
    "/",
    "/etc",
    "/usr/share/wordlists",
    "~",
    ".",
    "scan",
    "/tmp",
];

impl World for Fake {
    fn named(&self, command: &str) -> Named {
        match command {
            _ if ALIASES.iter().any(|(n, _)| *n == command) => Named::Alias,
            "echo" | "cd" | "export" | "print" | "read" | "source" | "alias" | "eval" | "true"
            | "command" | "builtin" | "exec" => Named::Builtin,
            "y" => Named::Function,
            "./run.sh" => Named::Program,
            _ if self.is_program(command) => Named::Program,
            _ => Named::Nothing,
        }
    }

    fn is_program(&self, command: &str) -> bool {
        matches!(command, "./run.sh" | "/usr/sbin/fdisk" | "echo" | "/bin/sh")
            || PROGRAMS.contains(&command)
            // Every tool of the specs is installed here.
            || nosh_spec::find(command).is_some_and(|_| !command.contains('/'))
    }

    fn alias(&self, name: &str) -> Option<&str> {
        ALIASES.iter().find(|(n, _)| *n == name).map(|(_, v)| *v)
    }

    fn is_interface(&self, name: &str) -> bool {
        name == "tun0"
    }

    fn in_scope(&self, host: &str) -> Option<bool> {
        // Only the tests that name it have an engagement.
        (host == "10.99.99.99").then_some(false)
    }

    fn is_global_alias(&self, word: &str) -> bool {
        word == "G"
    }

    fn path(&self, path: &str) -> PathKind {
        let bare = path.trim_end_matches('/');
        let bare = if bare.is_empty() { "/" } else { bare };
        if DIRS.contains(&bare) {
            return PathKind::Dir;
        }
        if FILES.contains(&path) {
            return PathKind::File;
        }
        let parent = bare.rsplit_once('/').map_or(".", |(p, _)| p);
        if DIRS.contains(&if parent.is_empty() { "/" } else { parent }) {
            PathKind::New
        } else {
            PathKind::Missing
        }
    }

    fn has_cdpath(&self) -> bool {
        false
    }

    fn is_mine(&self, address: IpAddr) -> bool {
        address.is_loopback() || address.to_string() == "10.10.14.7"
    }

    fn var(&self, name: &str) -> VarState {
        match name {
            "TARGET" => VarState::Set(Some("10.10.11.42".to_owned())),
            "WL" => VarState::Set(Some("/usr/share/wordlists".to_owned())),
            "PASS" | "LHOST" => VarState::Set(None),
            "NOPE" => VarState::Unset,
            _ => VarState::Unknown,
        }
    }
}

pub fn aliases() -> HashMap<String, String> {
    ALIASES
        .iter()
        .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
        .collect()
}

/// Paints with the cursor where `|>` is, or far from everything.
pub fn painted(marked: &str) -> (String, Painted) {
    let cursor = marked.find("|>");
    let line = marked.replacen("|>", "", 1);
    let script = nosh_line::parse_with(&line, Options::default(), &aliases());
    let painted = paint(&line, cursor.unwrap_or(usize::MAX), &script, &Fake, &Specs);
    (line, painted)
}

/// `kind(text)` for each region.
pub fn kinds(marked: &str) -> String {
    let (line, painted) = painted(marked);
    painted
        .regions
        .iter()
        .map(|r| format!("{}({})", r.kind, r.span.of(&line)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Runs each line and shows every difference at once.
pub fn check(cases: &[(&str, &str)]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(line, want)| {
            let got = kinds(line);
            (got != *want).then(|| format!("{line}\n  want {want}\n   got {got}"))
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

/// What a value is after a command that says nothing of it.
pub fn value(text: &str) -> String {
    kinds(&format!("echo {text}"))
        .strip_prefix("command.builtin(echo)")
        .unwrap_or_default()
        .trim()
        .to_owned()
}

pub fn check_values(cases: &[(&str, &str)]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(text, want)| {
            let got = value(text);
            (got != *want).then(|| format!("{text}\n  want {want}\n   got {got}"))
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}
