//! What makes a shell of the lab harmless, whatever is typed in it.
//!
//! A test types lines with real tools in them, and one day one of those lines
//! is run. So here nothing can come of it, and no test has to ask for that:
//!
//! - There is **no network**. Everything the lab starts lives in a network
//!   namespace that has nothing but a loopback that is down. Where that cannot
//!   be made and there is a way out, the lab does not start.
//! - `PATH` has **only stand-ins**: each program is a script that says how it
//!   was called. A test that needs a real one names it with [`crate::Home::real`],
//!   and it can only be one of [`HARMLESS`].

use std::fs::File;
use std::io::{self, BufRead, BufReader, Error};
use std::os::fd::AsRawFd;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// The programs of the machine that a shell here can be given: what zsh, your
/// `.zshrc` and the tests need to work. None of them removes files, talks to
/// anybody or is of a pentester.
pub const HARMLESS: &[&str] = &[
    // The shell, and what completion and powerlevel10k ask at the start.
    "zsh",
    "sh",
    "env",
    "uname",
    "id",
    "getent",
    "getconf",
    "locale",
    "infocmp",
    "tput",
    "tty",
    "stty",
    "clear",
    "dircolors",
    "mkfifo",
    "mktemp",
    "mv",
    "nproc",
    "ps",
    "kill",
    // Files and text.
    "awk",
    "basename",
    "cat",
    "cut",
    "date",
    "dirname",
    "echo",
    "false",
    "file",
    "gawk",
    "grep",
    "head",
    "less",
    "ln",
    "ls",
    "mawk",
    "mkdir",
    "od",
    "printf",
    "readlink",
    "realpath",
    "sed",
    "seq",
    "setsid",
    "sleep",
    "sort",
    "stat",
    "tail",
    "touch",
    "tr",
    "true",
    "uniq",
    "wc",
    "xargs",
    // What a `.zshrc` may put in the place of `ls` and `cat`, and its keys.
    "bat",
    "batcat",
    "fzf",
    "lsd",
    // Repositories of the temporary home, and interfaces of a network that
    // goes nowhere.
    "git",
    "ip",
];

/// Names that a test or a picture uses and no spec has.
const MORE: &[&str] = &[
    "ab",
    "apt",
    "apt-get",
    "bash",
    "cargo",
    "chmod",
    "cp",
    "docker",
    "doas",
    "find",
    "jq",
    "make",
    "man",
    "nano",
    "nvim",
    "pacman",
    "ping",
    "pip",
    "podman",
    "python",
    "python3",
    "rm",
    "rmdir",
    "ssh",
    "sudo",
    "systemctl",
    "tee",
    "time",
    "vi",
    "vim",
    "watch",
];

pub(crate) const SYSTEM: &[&str] = &[
    "/usr/local/bin",
    "/usr/bin",
    "/bin",
    "/usr/local/sbin",
    "/usr/sbin",
    "/sbin",
];

/// Has a program start where there is no network. Fails when there is no such
/// place: nothing is started then.
pub(crate) fn close(command: &mut Command) -> io::Result<()> {
    static NETWORK: OnceLock<Result<Option<Namespaces>, String>> = OnceLock::new();
    let network = NETWORK.get_or_init(|| network().map_err(|e| e.to_string()));
    let network = network.as_ref().map_err(|why| {
        Error::other(format!(
            "the lab has no way to be without a network ({why}), so it does not start a shell"
        ))
    })?;
    if let Some(Namespaces { user, net }) = network {
        let (user, net) = (user.as_raw_fd(), net.as_raw_fd());
        // SAFETY: only system calls between fork and exec, on descriptors that
        // are open for as long as this process lives.
        unsafe {
            command.pre_exec(move || {
                if libc::setns(user, libc::CLONE_NEWUSER) != 0
                    || libc::setns(net, libc::CLONE_NEWNET) != 0
                {
                    return Err(Error::last_os_error());
                }
                Ok(())
            });
        }
    }
    Ok(())
}

struct Namespaces {
    user: File,
    net: File,
}

/// `None` when this process has no way out already, as in a container that was
/// taken out of its network.
fn network() -> io::Result<Option<Namespaces>> {
    if no_way_out("self")? {
        return Ok(None);
    }
    let mut holder = Command::new("unshare")
        .args(["--map-current-user", "--net", "sh", "-c", "echo; read x"])
        .env_clear()
        .env("PATH", SYSTEM.join(":"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut line = String::new();
    if let Some(out) = holder.stdout.take() {
        BufReader::new(out).read_line(&mut line)?;
    }
    let made = (|| {
        if line.is_empty() {
            return Err(Error::other("`unshare` cannot make one here"));
        }
        let pid = holder.id().to_string();
        let open = |kind: &str| File::open(format!("/proc/{pid}/ns/{kind}"));
        let made = Namespaces {
            user: open("user")?,
            net: open("net")?,
        };
        if !no_way_out(&pid)? {
            return Err(Error::other("the one that was made has a way out"));
        }
        Ok(made)
    })();
    // It ends when nobody can write to it; the namespaces stay with us.
    drop(holder.stdin.take());
    let _ = holder.wait();
    made.map(Some)
}

/// Whether the network of a process leads nowhere: no route but those of the
/// loopback.
fn no_way_out(process: &str) -> io::Result<bool> {
    let read = |name: &str| std::fs::read_to_string(format!("/proc/{process}/net/{name}"));
    let four = read("route")?;
    // A machine without IPv6 does not have this one.
    let six = read("ipv6_route").unwrap_or_default();
    let theirs = |line: &str| line.split_whitespace().next_back() != Some("lo");
    Ok(four.lines().skip(1).all(|l| l.trim().is_empty()) && !six.lines().any(theirs))
}

/// The stand-ins, shared by the homes of this process and removed with the
/// last of them.
pub(crate) struct Tools {
    root: PathBuf,
}

impl Tools {
    pub(crate) fn get(base: &Path) -> io::Result<Arc<Self>> {
        static TOOLS: Mutex<Weak<Tools>> = Mutex::new(Weak::new());
        let mut shared = TOOLS
            .lock()
            .map_err(|_| Error::other("another shell failed while the tools were made"))?;
        if let Some(tools) = shared.upgrade() {
            return Ok(tools);
        }
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let root = base.join(format!("{}-{number}.tools", std::process::id()));
        // What a process of the same number left when it was killed.
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("names"))?;
        std::fs::create_dir_all(root.join("machine"))?;
        let tools = Arc::new(Self { root });
        let stand_in = tools.root.join("stand-in");
        std::fs::write(&stand_in, "#!/bin/sh\necho \"stand-in ${0##*/} $*\"\n")?;
        std::fs::set_permissions(&stand_in, PermissionsExt::from_mode(0o755))?;
        for name in nosh_spec::names().chain(MORE.iter().chain(HARMLESS).copied()) {
            tools.stand_in("names", name)?;
        }
        *shared = Arc::downgrade(&tools);
        Ok(tools)
    }

    fn stand_in(&self, folder: &str, name: &str) -> io::Result<()> {
        if name.contains('/') {
            return Ok(());
        }
        match symlink("../stand-in", self.root.join(folder).join(name)) {
            Err(error) if error.kind() != io::ErrorKind::AlreadyExists => Err(error),
            _ => Ok(()),
        }
    }

    /// The tools nosh knows, and what the tests name.
    pub(crate) fn names(&self) -> PathBuf {
        self.root.join("names")
    }

    /// Every name this machine has, for a shell that looks like yours, with a
    /// `PATH` as long.
    pub(crate) fn machine(&self) -> io::Result<PathBuf> {
        for folder in SYSTEM.iter().filter_map(|d| std::fs::read_dir(d).ok()) {
            for entry in folder {
                // fzf gives the history to perl where there is one, and to awk
                // where there is not: that one is real.
                let name = entry?.file_name();
                if let Some(name) = name.to_str().filter(|n| *n != "perl") {
                    self.stand_in("machine", name)?;
                }
            }
        }
        Ok(self.root.join("machine"))
    }
}

impl Drop for Tools {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Puts a real program in a folder. An error when it is not one of the few
/// that can be; nothing when the machine does not have it.
pub(crate) fn real(folder: &Path, name: &str) -> io::Result<()> {
    if !HARMLESS.contains(&name) {
        return Err(Error::other(format!(
            "{name} is not one of the harmless programs of the lab (cage.rs)"
        )));
    }
    let place = folder.join(name);
    match find(name) {
        Some(path) if !place.is_symlink() => symlink(path, place),
        _ => Ok(()),
    }
}

/// Where the machine has a program: a shell is started by its path, because
/// its own `PATH` does not have it.
pub(crate) fn find(name: &str) -> Option<PathBuf> {
    let places = SYSTEM.iter().map(|d| Path::new(d).join(name));
    places.into_iter().find(|p| p.is_file())
}
