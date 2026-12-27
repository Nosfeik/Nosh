//! The commands that run another command given after them.

/// How a prefix reads what comes before the command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrefixSpec {
    pub name: &'static str,
    /// Options that take the next word as their value.
    pub valued: &'static [&'static str],
    /// Words that are the prefix's own before the command: the `10s` of
    /// `timeout 10s nmap`.
    pub words: u8,
    /// `NAME=value` words are assignments, as after `env` and `sudo`.
    pub assigns: bool,
}

const fn spec(
    name: &'static str,
    valued: &'static [&'static str],
    words: u8,
    assigns: bool,
) -> PrefixSpec {
    PrefixSpec {
        name,
        valued,
        words,
        assigns,
    }
}

/// Written by hand. Checked against the `--help` of util-linux 2.41, coreutils
/// 9, sudo 1.9, findutils 4.10, procps 4 and systemd; from memory: `doas`,
/// `faketime`, `ltrace`, `proxychains`, `rlwrap`, `strace`, `torsocks` and
/// `unbuffer`.
const PREFIXES: &[PrefixSpec] = &[
    spec("builtin", &[], 0, false),
    spec("chroot", &[], 1, false),
    spec("chrt", &["-T", "-P", "-D"], 1, false),
    spec("command", &[], 0, false),
    spec("coproc", &[], 0, false),
    spec("dbus-run-session", &[], 0, false),
    spec("doas", &["-u", "-C"], 0, false),
    spec("env", &["-u", "--unset", "-C", "--chdir", "-S"], 0, true),
    spec("exec", &["-a"], 0, false),
    spec(
        "fakeroot",
        &["-l", "--lib", "-f", "--faked", "-s", "-i"],
        0,
        false,
    ),
    spec("faketime", &["-f", "-p"], 1, false),
    spec(
        "flock",
        &["-w", "--timeout", "-E", "--conflict-exit-code"],
        1,
        false,
    ),
    spec("ionice", &["-c", "-n", "--class", "--classdata"], 0, false),
    spec(
        "ltrace",
        &["-e", "-o", "-p", "-s", "-u", "-n", "-l", "-x"],
        0,
        false,
    ),
    spec("nice", &["-n", "--adjustment"], 0, false),
    spec("nocorrect", &[], 0, false),
    spec("noglob", &[], 0, false),
    spec("nohup", &[], 0, false),
    spec(
        "nsenter",
        &["-t", "--target", "-N", "-W", "--wdns"],
        0,
        false,
    ),
    spec("pkexec", &["--user"], 0, false),
    spec("prime-run", &[], 0, false),
    spec("proxychains", &["-f"], 0, false),
    spec("proxychains-ng", &["-f"], 0, false),
    spec("proxychains4", &["-f"], 0, false),
    spec(
        "rlwrap",
        &["-f", "-H", "-s", "-C", "-b", "-S", "-p"],
        0,
        false,
    ),
    spec(
        "runuser",
        &["-u", "--user", "-g", "--group", "-G", "-w"],
        0,
        false,
    ),
    spec(
        "setpriv",
        &[
            "--ambient-caps",
            "--inh-caps",
            "--bounding-set",
            "--ruid",
            "--euid",
            "--rgid",
            "--egid",
            "--reuid",
            "--regid",
            "--groups",
            "--securebits",
            "--pdeathsig",
            "--selinux-label",
            "--apparmor-profile",
            "--seccomp-filter",
        ],
        0,
        false,
    ),
    spec("setsid", &[], 0, false),
    spec(
        "stdbuf",
        &["-i", "-o", "-e", "--input", "--output", "--error"],
        0,
        false,
    ),
    spec(
        "strace",
        &[
            "-e", "-o", "-p", "-s", "-u", "-E", "-P", "-I", "-a", "-S", "-X",
        ],
        0,
        false,
    ),
    spec(
        "sudo",
        &[
            "-u",
            "--user",
            "-g",
            "--group",
            "-h",
            "--host",
            "-p",
            "--prompt",
            "-C",
            "--close-from",
            "-D",
            "--chdir",
            "-R",
            "--chroot",
            "-T",
            "--command-timeout",
            "-r",
            "--role",
            "-t",
            "--type",
            "-U",
            "--other-user",
        ],
        0,
        true,
    ),
    spec(
        "systemd-run",
        &[
            "-u",
            "--unit",
            "-p",
            "--property",
            "-E",
            "--setenv",
            "-H",
            "--host",
            "-M",
            "--machine",
            "-C",
            "--capsule",
            "--slice",
            "--description",
            "--uid",
            "--gid",
            "--nice",
            "--working-directory",
        ],
        0,
        false,
    ),
    spec("taskset", &[], 1, false),
    spec("time", &[], 0, false),
    spec(
        "timeout",
        &["-k", "--kill-after", "-s", "--signal"],
        1,
        false,
    ),
    spec("torify", &[], 0, false),
    spec("torsocks", &["-a", "-P", "-u", "-p"], 0, false),
    spec("unbuffer", &[], 0, false),
    spec(
        "unshare",
        &[
            "-R",
            "--root",
            "-w",
            "--wd",
            "-S",
            "--setuid",
            "-G",
            "--setgid",
            "--map-user",
            "--map-group",
        ],
        0,
        false,
    ),
    spec("watch", &["-n", "--interval", "-q", "--equexit"], 0, false),
    spec(
        "xargs",
        &[
            "-I",
            "-n",
            "--max-args",
            "-P",
            "--max-procs",
            "-L",
            "--max-lines",
            "-d",
            "--delimiter",
            "-a",
            "--arg-file",
            "-s",
            "--max-chars",
            "-E",
            "--process-slot-var",
        ],
        0,
        false,
    ),
];

pub fn find(name: &str) -> Option<&'static PrefixSpec> {
    PREFIXES
        .binary_search_by(|p| p.name.cmp(name))
        .ok()
        .and_then(|at| PREFIXES.get(at))
}

/// Every one of them.
pub fn names() -> impl Iterator<Item = &'static str> {
    PREFIXES.iter().map(|p| p.name)
}

impl PrefixSpec {
    /// How many of the words after it are its own, before the command it runs.
    /// `None` when the command is not among them yet.
    pub fn own(&self, words: &[String]) -> Option<usize> {
        let mut left = self.words;
        let mut at = 0;
        while let Some(word) = words.get(at) {
            if self.valued.contains(&word.as_str()) {
                at += 1;
            } else if word == "--" {
                return (at + 1 < words.len()).then_some(at + 1);
            } else if !word.starts_with('-') && !(self.assigns && word.contains('=')) {
                if left == 0 {
                    return Some(at);
                }
                left -= 1;
            }
            at += 1;
        }
        None
    }
}

/// The commands whose `name=value` arguments are assignments.
pub fn declares(name: &str) -> bool {
    matches!(
        name,
        "typeset" | "declare" | "local" | "export" | "readonly" | "integer" | "float" | "alias"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn where_the_command_starts() {
        let own = |line: &str| {
            let mut words = line.split(' ').map(str::to_owned);
            let prefix = find(&words.next().unwrap()).unwrap();
            prefix.own(&words.collect::<Vec<_>>())
        };
        assert_eq!(own("proxychains4 -q nmap -p"), Some(1));
        assert_eq!(own("proxychains4 -f x.conf nmap"), Some(2));
        assert_eq!(own("sudo -u root A=1 id"), Some(3));
        assert_eq!(own("timeout 10s nmap"), Some(1));
        assert_eq!(own("timeout 10s"), None);
    }

    #[test]
    fn the_table_is_sorted() {
        // `find` is a binary search.
        assert!(PREFIXES.is_sorted_by(|a, b| a.name < b.name));
        assert!(find("sudo").is_some_and(|s| s.assigns));
        assert!(find("nmap").is_none());
    }
}
