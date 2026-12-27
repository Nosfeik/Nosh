//! What a prompt can say: everything the drawing needs, already found out.
//! The daemon fills it from the shell and the machine; the configurator, from
//! made-up situations.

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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Place {
    Home,
    /// It cannot be written.
    Locked,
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
    pub target: Option<String>,
    /// The name of the engagement, when this is not its folder.
    pub outside: Option<String>,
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
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            columns: 80,
            indent: 0,
            pictures: true,
            logo: ARCH,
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
