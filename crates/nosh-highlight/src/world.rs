//! What a line means on this machine and in this shell.

use nosh_core::disk::Kind as DiskKind;
use nosh_core::net::Interface;
use nosh_core::{Shared, Shell, Var};
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    Alias,
    Builtin,
    Function,
    Program,
    /// Nothing has that name.
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathKind {
    Dir,
    File,
    /// It does not exist, and its folder does: it could be made.
    New,
    Missing,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VarState {
    Unset,
    Set(Option<String>),
    /// The shell has not been asked yet.
    Unknown,
}

pub trait World {
    fn named(&self, command: &str) -> Named;
    /// Whether a program has that name, whatever the shell calls so: after
    /// `sudo` and inside `sh -c` there are no aliases, functions or builtins.
    fn is_program(&self, command: &str) -> bool;
    /// What an alias stands for.
    fn alias(&self, name: &str) -> Option<&str>;
    fn is_global_alias(&self, word: &str) -> bool;
    /// A path as written, with `~` or relative, already without quotes.
    fn path(&self, path: &str) -> PathKind;
    fn var(&self, name: &str) -> VarState;
    /// Whether `cd` looks in more folders than this one.
    fn has_cdpath(&self) -> bool;
    /// Whether an address is one of this machine.
    fn is_mine(&self, address: IpAddr) -> bool;
    /// `tun0`: a network interface of this machine.
    fn is_interface(&self, name: &str) -> bool;
    /// Whether a host is one of the targets of the engagement; `None` when
    /// there is no list to look in.
    fn in_scope(&self, host: &str) -> Option<bool>;
}

/// Whether a host is among the targets of the engagement in force, as
/// [`World::in_scope`] says. Who keeps the engagements gives it.
pub type InScope = fn(&str) -> Option<bool>;

/// The real one: what the shell told, and the disk.
pub struct ShellWorld<'a> {
    shell: &'a Shell,
    shared: &'a Shared,
    in_scope: InScope,
    waiting: Cell<bool>,
    /// What was asked while this line was painted: several rules ask for the
    /// same path.
    paths: RefCell<HashMap<String, PathKind>>,
    programs: RefCell<HashMap<String, bool>>,
    interfaces: OnceCell<Vec<Interface>>,
}

impl<'a> ShellWorld<'a> {
    pub fn new(shell: &'a Shell, shared: &'a Shared, in_scope: InScope) -> Self {
        Self {
            shell,
            shared,
            in_scope,
            waiting: Cell::new(false),
            paths: RefCell::default(),
            programs: RefCell::default(),
            interfaces: OnceCell::new(),
        }
    }

    /// Whether some disk did not answer in time: the line is worth painting
    /// again when it does.
    pub fn waiting(&self) -> bool {
        self.waiting.get()
    }

    fn interfaces(&self) -> &[Interface] {
        self.interfaces.get_or_init(|| self.shared.net.interfaces())
    }

    fn resolve(&self, text: &str) -> Option<PathBuf> {
        if text.is_empty() || text.contains('\0') {
            return None;
        }
        let Some(rest) = text.strip_prefix('~') else {
            return Some(self.shell.cwd.join(text));
        };
        let (name, rest) = rest.split_once('/').unwrap_or((rest, ""));
        let base = match name {
            "" => self.shell.home.clone(),
            "+" => self.shell.cwd.clone(),
            _ => match self.shell.named_dirs.get(name) {
                Some(dir) => PathBuf::from(dir),
                None => home_of(name)?,
            },
        };
        Some(if rest.is_empty() {
            base
        } else {
            base.join(rest)
        })
    }

    fn kind(&self, path: &Path) -> PathKind {
        match self.shared.disk.kind(path) {
            DiskKind::Dir => PathKind::Dir,
            DiskKind::File => PathKind::File,
            DiskKind::Missing => PathKind::Missing,
            DiskKind::Hidden => PathKind::Unknown,
            DiskKind::Unknown => {
                self.waiting.set(true);
                PathKind::Unknown
            }
        }
    }
}

/// `~www-data`, from `/etc/passwd`.
fn home_of(user: &str) -> Option<PathBuf> {
    let users = std::fs::read_to_string("/etc/passwd").ok()?;
    users.lines().find_map(|line| {
        let mut fields = line.split(':');
        (fields.next()? == user).then(|| fields.nth(4).map(PathBuf::from))?
    })
}

impl World for ShellWorld<'_> {
    fn named(&self, command: &str) -> Named {
        let shell = self.shell;
        if shell.aliases.contains_key(command) {
            return Named::Alias;
        }
        if shell.functions.contains(command) {
            return Named::Function;
        }
        if shell.builtins.contains(command) {
            return Named::Builtin;
        }
        if self.is_program(command) {
            return Named::Program;
        }
        if command.contains('/') || command.starts_with('~') {
            let dir = shell.options.contains("autocd") && self.path(command) == PathKind::Dir;
            return if dir { Named::Program } else { Named::Nothing };
        }
        // `script.py` alone, after `alias -s py=python3`.
        match command.rsplit_once('.') {
            Some((_, suffix)) if shell.suffix_aliases.contains(suffix) => Named::Alias,
            _ if shell.options.contains("autocd") && self.path(command) == PathKind::Dir => {
                Named::Program
            }
            _ => Named::Nothing,
        }
    }

    fn is_program(&self, command: &str) -> bool {
        if command.contains('/') || command.starts_with('~') {
            return self.resolve(command).is_some_and(|path| {
                match self.kind(&path) {
                    PathKind::File => nosh_core::commands::executable(&path),
                    // A disk that does not answer: nothing can be said.
                    PathKind::Unknown => true,
                    _ => false,
                }
            });
        }
        if let Some(known) = self.programs.borrow().get(command) {
            return *known;
        }
        let found = self
            .shared
            .commands
            .find(&self.shell.path, command)
            .is_some();
        self.programs.borrow_mut().insert(command.to_owned(), found);
        found
    }

    fn alias(&self, name: &str) -> Option<&str> {
        self.shell.aliases.get(name).map(String::as_str)
    }

    fn is_global_alias(&self, word: &str) -> bool {
        self.shell.global_aliases.contains(word)
    }

    fn is_interface(&self, name: &str) -> bool {
        self.interfaces().iter().any(|i| i.name == name)
    }

    fn in_scope(&self, host: &str) -> Option<bool> {
        (self.in_scope)(host)
    }

    fn path(&self, path: &str) -> PathKind {
        if let Some(kind) = self.paths.borrow().get(path) {
            return *kind;
        }
        let Some(full) = self.resolve(path) else {
            return PathKind::Missing;
        };
        let kind = match self.kind(&full) {
            PathKind::Missing => match full.parent().map(|p| self.kind(p)) {
                Some(PathKind::Dir) => PathKind::New,
                Some(PathKind::Unknown) => PathKind::Unknown,
                _ => PathKind::Missing,
            },
            kind => kind,
        };
        self.paths.borrow_mut().insert(path.to_owned(), kind);
        kind
    }

    fn has_cdpath(&self) -> bool {
        self.shell
            .extra
            .get("cdpath")
            .is_some_and(|p| !p.is_empty())
    }

    fn is_mine(&self, address: IpAddr) -> bool {
        address.is_loopback() || self.interfaces().iter().any(|i| i.address == address)
    }

    fn var(&self, name: &str) -> VarState {
        // What every shell has.
        const ALWAYS: &[&str] = &[
            "HOME", "PATH", "PWD", "OLDPWD", "USER", "SHELL", "RANDOM", "SECONDS", "UID", "EUID",
        ];
        if name == "HOME" {
            return VarState::Set(self.shell.home.to_str().map(str::to_owned));
        }
        if name == "PWD" {
            return VarState::Set(self.shell.cwd.to_str().map(str::to_owned));
        }
        if ALWAYS.contains(&name) {
            return VarState::Set(None);
        }
        match self.shell.vars.get(name) {
            Some(Var::Unset) => VarState::Unset,
            Some(Var::Set(value)) => VarState::Set(value.clone()),
            None => VarState::Unknown,
        }
    }
}
