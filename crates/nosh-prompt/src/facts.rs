//! What a prompt can say: everything the drawing needs, already found out.
//! The daemon fills it from the shell and the machine; the configurator, from
//! made-up situations.

use crate::piece::Said;
use nosh_config::section::Piece;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// One folder of the path. The first is `~`, or empty for a path from `/`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Part {
    pub name: String,
    /// The least that tells it from the folders beside it. `None` when it is
    /// not to be cut: an anchor, or one with nothing to win.
    pub short: Option<String>,
    /// The first, the last, a repository, the engagement's.
    pub anchor: bool,
}

/// Which picture goes before the path.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Place {
    Home,
    /// It cannot be written.
    Locked,
    /// Somebody took it away while the shell was in it.
    Gone,
    /// The way to it goes through a link.
    Linked {
        locked: bool,
        /// The path without links.
        real: Vec<Part>,
    },
    #[default]
    Open,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Folder {
    pub parts: Vec<Part>,
    pub place: Place,
}

/// Where `HEAD` is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Head {
    Branch(String),
    /// The first eight digits of a commit without a branch.
    Commit(String),
}

/// What is different from the last commit, and from the branch it follows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Changes {
    pub behind: usize,
    pub ahead: usize,
    /// `rebase`, `merge`...: something is half done.
    pub action: Option<&'static str>,
    pub conflicts: usize,
    pub staged: usize,
    pub changed: usize,
    pub untracked: usize,
    pub more: crate::git::More,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Git {
    pub head: Head,
    pub changes: Changes,
    /// It is still being looked at, and this is what was known before.
    pub stale: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Tunnel {
    #[default]
    None,
    /// Its address: the one the target sees.
    Up(String),
    /// There was one with this target, and it is gone. Its name.
    Down(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Facts {
    pub folder: Folder,
    pub git: Option<Git>,
    /// How the last command ended, when it was not well.
    pub failed: Option<i32>,
    /// The code of each part of the last pipeline, if it had more than one.
    pub pipe: Vec<i32>,
    /// Seconds the last command took, when that is worth saying.
    pub took: Option<u64>,
    pub jobs: usize,
    /// Root in this very machine. In a container it is the usual thing.
    pub root: bool,
    /// The name of the container.
    pub container: Option<String>,
    /// `user@host`, over SSH.
    pub remote: Option<String>,
    pub tunnel: Tunnel,
    /// How many tunnels are up besides that one.
    pub tunnels: usize,
    pub target: Option<String>,
    /// The name of the engagement, when this is not its folder.
    pub outside: Option<String>,
    /// Thousandths of a second the last command took, whatever it was.
    pub ran: Option<u64>,
    /// What each of the other pieces has found out. One that has nothing to
    /// say, or does not know yet, is not here.
    pub said: BTreeMap<Piece, Said>,
    /// The ones that are not for this folder or for the line being typed.
    pub hidden: BTreeSet<Piece>,
}

/// Where it is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Canvas {
    pub columns: usize,
    /// Cells zsh leaves free at the right (`ZLE_RPROMPT_INDENT`).
    pub indent: usize,
    /// The font has pictures; the console of Linux does not.
    pub pictures: bool,
    /// The logo of the distribution.
    pub logo: char,
    /// The words before a piece, in English.
    pub english: bool,
    /// It is the sample of a configurator, where each piece says something: an
    /// error and a container that are there to be seen do not change the mark
    /// nor the sign, which are to be seen as they were chosen.
    pub sample: bool,
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            columns: 80,
            indent: 0,
            pictures: true,
            logo: ARCH,
            english: false,
            sample: false,
        }
    }
}

pub const ARCH: char = '\u{f303}';

/// The logo that goes with an `ID` of `/etc/os-release`.
pub fn logo(id: &str) -> char {
    match id {
        "arch" | "blackarch" | "archarm" => ARCH,
        "kali" => '\u{f327}',
        "debian" => '\u{f306}',
        "ubuntu" => '\u{f31b}',
        "parrot" => '\u{f329}',
        "fedora" => '\u{f30a}',
        "manjaro" => '\u{f312}',
        "nixos" => '\u{f313}',
        "alpine" => '\u{f300}',
        "gentoo" => '\u{f30d}',
        "linuxmint" => '\u{f30e}',
        "endeavouros" => '\u{f322}',
        "raspbian" => '\u{f315}',
        "centos" => '\u{f304}',
        "rhel" => '\u{f316}',
        _ => '\u{f31a}',
    }
}

/// What was written as a target, in as little room as it can be read: an address
/// whole, a name up to 24 cells, only host and port of a URL.
pub fn target(text: &str) -> Option<String> {
    let text = text.trim();
    let host = match text.split_once("://") {
        Some((_, rest)) => {
            let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
            host.rsplit_once('@').map_or(host, |(_, host)| host)
        }
        None => text,
    };
    if host.is_empty() {
        return None;
    }
    let count = host.chars().count();
    if count <= TARGET || host.parse::<std::net::IpAddr>().is_ok() {
        return Some(host.to_owned());
    }
    // As many whole labels as fit, else as many letters.
    let mut kept = String::new();
    for label in host.split('.') {
        let more = kept.chars().count() + label.chars().count() + usize::from(!kept.is_empty());
        if more >= TARGET {
            break;
        }
        if !kept.is_empty() {
            kept.push('.');
        }
        kept.push_str(label);
    }
    if kept.is_empty() {
        kept = host.chars().take(TARGET - 1).collect();
    }
    Some(kept + "…")
}

const TARGET: usize = 24;

/// The name of a signal, without `SIG`, from the code of a command it ended.
pub fn signal(code: i32) -> Option<&'static str> {
    const NAMES: [&str; 31] = [
        "HUP", "INT", "QUIT", "ILL", "TRAP", "ABRT", "BUS", "FPE", "KILL", "USR1", "SEGV", "USR2",
        "PIPE", "ALRM", "TERM", "STKFLT", "CHLD", "CONT", "STOP", "TSTP", "TTIN", "TTOU", "URG",
        "XCPU", "XFSZ", "VTALRM", "PROF", "WINCH", "POLL", "PWR", "SYS",
    ];
    let number = usize::try_from(code).ok()?.checked_sub(129)?;
    NAMES.get(number).copied()
}

/// The codes of a pipeline, as `$pipestatus` says them. One alone is not a
/// pipeline.
pub fn codes(text: &str) -> Vec<i32> {
    let codes: Vec<i32> = text.split(' ').map_while(|c| c.parse().ok()).collect();
    if codes.len() > 1 { codes } else { Vec::new() }
}

/// Who is in front of this machine.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Me {
    pub user: String,
    pub host: String,
    /// It is not the one who logged in: `su` or `sudo` was in between.
    pub other: bool,
}

/// It does not change while the daemon lives, which is always of one user.
pub fn me() -> &'static Me {
    static ME: OnceLock<Me> = OnceLock::new();
    ME.get_or_init(|| {
        let read = |path| std::fs::read_to_string(path).unwrap_or_default();
        // SAFETY: it only answers a number.
        let user = unsafe { libc::geteuid() };
        let host = read("/proc/sys/kernel/hostname");
        Me {
            user: named(&read("/etc/passwd"), user).unwrap_or_else(|| user.to_string()),
            host: host.trim().split('.').next().unwrap_or_default().to_owned(),
            other: changed(&read("/proc/self/loginuid"), user),
        }
    })
}

fn named(passwd: &str, user: u32) -> Option<String> {
    passwd.lines().find_map(|line| {
        let mut parts = line.split(':');
        let name = parts.next()?;
        (parts.nth(1)?.parse() == Ok(user)).then(|| name.to_owned())
    })
}

/// The kernel remembers who logged in through any `su`. It does not know in a
/// container, and says the highest number.
fn changed(login: &str, user: u32) -> bool {
    let login = login.trim().parse().unwrap_or(u32::MAX);
    login != u32::MAX && login != user
}

/// `42s`, `4m 12s`, `1h 03m`.
pub fn lasted(seconds: u64) -> String {
    match seconds {
        0..60 => format!("{seconds}s"),
        60..3600 => format!("{}m {:02}s", seconds / 60, seconds % 60),
        _ => format!("{}h {:02}m", seconds / 3600, seconds / 60 % 60),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_in_little_room() {
        for (written, shown) in [
            ("10.10.11.42", "10.10.11.42"),
            ("10.10.11.0/24", "10.10.11.0/24"),
            (
                "2001:db8:85a3:8d3:1319:8a2e:370:7348",
                "2001:db8:85a3:8d3:1319:8a2e:370:7348",
            ),
            ("dc01.olmeca.htb", "dc01.olmeca.htb"),
            (
                "portal.olmeca.internal.example.com",
                "portal.olmeca.internal…",
            ),
            (
                "averyveryverylongnamewithoutdots",
                "averyveryverylongnamewi…",
            ),
            ("https://olmeca.htb:8443/login?next=/a", "olmeca.htb:8443"),
            ("ftp://svc:Otono2026@10.10.11.42/x", "10.10.11.42"),
        ] {
            assert_eq!(target(written).as_deref(), Some(shown));
        }
        assert_eq!(target(" "), None);
        assert_eq!(target("http://"), None);
    }

    #[test]
    fn who_is_here() {
        let passwd = "root:x:0:0::/root:/bin/sh\nana:x:1000:1000:Ana:/home/ana:/bin/zsh\n";
        assert_eq!(named(passwd, 1000).as_deref(), Some("ana"));
        assert_eq!(named(passwd, 1001), None);
        assert!(changed("1000\n", 1001));
        assert!(!changed("1000", 1000));
        assert!(!changed("4294967295", 1000));
        assert!(!changed("", 1000));
    }

    #[test]
    fn a_pipeline() {
        assert_eq!(codes("1 0 141"), [1, 0, 141]);
        assert_eq!(codes("1"), []);
        assert_eq!(codes(""), []);
    }

    #[test]
    fn codes_and_times() {
        assert_eq!(signal(130), Some("INT"));
        assert_eq!(signal(137), Some("KILL"));
        assert_eq!(signal(139), Some("SEGV"));
        for code in [0, 1, 127, 128, 255, -1] {
            assert_eq!(signal(code), None, "{code}");
        }
        for (seconds, text) in [
            (42, "42s"),
            (252, "4m 12s"),
            (61, "1m 01s"),
            (3780, "1h 03m"),
            (93_600, "26h 00m"),
        ] {
            assert_eq!(lasted(seconds), text);
        }
    }
}
