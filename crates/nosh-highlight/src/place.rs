//! What the commands before one did to the shell and to the disk, as far as it
//! can be told by reading: `cd /tmp && ls x` looks in `/tmp`, and what `make`
//! leaves behind is not missing. It exists so that a line that is right never
//! looks wrong.

use crate::world::{PathKind, World};

/// The folder a command runs in.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Base {
    /// The shell's own.
    Here,
    At(String),
    /// `cd $dir`, `cd -`: somewhere.
    Unknown,
    /// Another machine: `ssh host ls /etc`.
    Elsewhere,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Place {
    base: Base,
    /// A command that may leave files behind has run.
    made: bool,
    /// One that may bring new commands: `pacman -S`, `source`, `PATH=`.
    pub installed: bool,
    /// One that may set variables: `source`, `eval`, a function.
    pub sourced: bool,
    /// Functions defined in the line.
    pub functions: Vec<String>,
}

/// These leave no file behind. A command that is not here may.
const HARMLESS: &[&str] = &[
    ":", "alias", "awk", "bg", "cat", "cd", "cut", "date", "df", "dig", "disown", "du", "echo",
    "env", "export", "false", "fg", "file", "free", "grep", "head", "hexdump", "history", "host",
    "hostname", "id", "ip", "jobs", "jq", "kill", "less", "local", "ls", "lsd", "man", "more",
    "nslookup", "pidof", "ping", "popd", "print", "printf", "ps", "pushd", "pwd", "read",
    "readlink", "realpath", "rg", "set", "setopt", "sleep", "ss", "stat", "tail", "time", "tr",
    "true", "type", "typeset", "uname", "uniq", "unset", "wc", "whence", "whereis", "which",
    "whoami", "whois", "xxd",
];

/// These bring commands that were not there.
const INSTALLERS: &[&str] = &[
    ".", "alias", "apt", "apt-get", "asdf", "autoload", "brew", "bundle", "cargo", "cmake",
    "conda", "dnf", "docker", "dpkg", "emerge", "eval", "flatpak", "gem", "go", "hash", "make",
    "mamba", "meson", "ninja", "nix", "nix-env", "npm", "pacman", "paru", "path", "pip", "pip3",
    "pipx", "pnpm", "poetry", "rehash", "rustup", "snap", "source", "uv", "yarn", "yay", "yum",
    "zypper",
];

/// Whether a tool talks to the hosts that packages and code come from.
pub fn brings_things(tool: &str) -> bool {
    matches!(tool, "git" | "svn" | "hg" | "gh") || INSTALLERS.binary_search(&tool).is_ok()
}

impl Default for Place {
    fn default() -> Self {
        Self {
            base: Base::Here,
            made: false,
            installed: false,
            sourced: false,
            functions: Vec::new(),
        }
    }
}

impl Place {
    /// Of a command that runs on another machine.
    pub fn elsewhere() -> Self {
        Self {
            base: Base::Elsewhere,
            made: true,
            installed: true,
            sourced: true,
            functions: Vec::new(),
        }
    }

    pub fn is_elsewhere(&self) -> bool {
        self.base == Base::Elsewhere
    }

    /// Whether a file that is not there now may be when its command runs.
    pub fn may_appear(&self) -> bool {
        self.made || self.base == Base::Unknown
    }

    /// Goes back to the folder of `other`, after the `)` of a subshell.
    pub fn return_to(&mut self, other: &Self) {
        self.base = other.base.clone();
    }

    /// A path as the world has to be asked for it; `None` when nobody knows
    /// where it is.
    pub fn locate(&self, path: &str) -> Option<String> {
        let own = path.starts_with(['/', '~']);
        match &self.base {
            Base::Elsewhere => None,
            Base::Unknown if !own => None,
            Base::At(dir) if !own => Some(format!("{}/{path}", dir.trim_end_matches('/'))),
            _ => Some(path.to_owned()),
        }
    }

    pub fn path(&self, world: &dyn World, path: &str) -> PathKind {
        let found = match &self.base {
            Base::Here => world.path(path),
            _ => match self.locate(path) {
                Some(path) => world.path(&path),
                None => return PathKind::Unknown,
            },
        };
        match found {
            PathKind::New | PathKind::Missing if self.made => PathKind::Unknown,
            found => found,
        }
    }

    /// Something was written.
    pub fn wrote(&mut self) {
        self.made = true;
    }

    /// Takes note of a command that comes before the next ones. `argument` is
    /// the first of its arguments that is no option: `None` when there is
    /// none, and `Some(None)` when it is not known.
    pub fn after(&mut self, world: &dyn World, tool: &str, argument: Option<Option<&str>>) {
        match tool {
            "cd" | "pushd" | "chdir" => {
                let to = match argument {
                    None => Some("~".to_owned()),
                    Some(Some("-")) => None,
                    Some(Some(dir)) => self.locate(dir),
                    Some(None) => None,
                };
                if self.base != Base::Elsewhere {
                    self.base = match to {
                        Some(dir) if world.path(&dir) == PathKind::Dir => Base::At(dir),
                        _ => Base::Unknown,
                    };
                }
                return;
            }
            // `z`, `zi`, `j`: they jump where only they know.
            "popd" | "z" | "zi" | "j" if self.base != Base::Elsewhere => {
                self.base = Base::Unknown;
                return;
            }
            _ => {}
        }
        if INSTALLERS.contains(&tool) {
            self.installed = true;
        }
        if matches!(
            tool,
            "." | "source" | "eval" | "zparseopts" | "zstat" | "set"
        ) {
            self.sourced = true;
        }
        self.made |= HARMLESS.binary_search(&tool).is_err();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_are_sorted() {
        assert!(HARMLESS.is_sorted());
        assert!(INSTALLERS.is_sorted());
    }
}
