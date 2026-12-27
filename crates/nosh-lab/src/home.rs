//! Temporary homes.

use crate::cage::{self, Tools};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

/// A home folder, removed when it goes out of scope (unless `NOSH_LAB_KEEP`
/// is set), with the daemon that was started for it.
///
/// Its shells have no network, and every program in their `PATH` is a
/// stand-in: see [`crate::cage`].
pub struct Home {
    root: PathBuf,
    /// The folder of every home of the lab. A `PATH` can only be of it.
    base: PathBuf,
    /// The real programs of this home, before the stand-ins.
    real: PathBuf,
    tools: Arc<Tools>,
    /// Variables for the shell, over the few it always has.
    pub env: Vec<(String, String)>,
    /// zsh options of the command line, as `-f`.
    pub args: Vec<String>,
    /// What the terminal says its background is (`rgb:1616/1818/1d1d`); one
    /// that does not know how to answer when it is `None`.
    pub background: Option<String>,
    /// A program, with its arguments, that runs the shell inside something: a
    /// network of its own, with `unshare`.
    pub inside: Vec<String>,
}

impl Home {
    /// An empty one, with nosh loaded by its `.zshrc`, a short prompt that is
    /// not nosh's, and `ls` and `cat` as they are: here `lsd` and `bat` may be
    /// stand-ins.
    pub fn plain() -> io::Result<Self> {
        let home = Self::empty()?;
        home.write(
            ".zshrc",
            "PS1='> '\nNOSH_PROMPT=${NOSH_PROMPT:-0}\nNOSH_TOOLS=${NOSH_TOOLS:-0}\nsource $NOSH_LAB_PLUGIN\n",
        )?;
        Ok(home)
    }

    /// Without anything: write a `.zshrc` before starting a shell.
    pub fn empty() -> io::Result<Self> {
        static COUNT: AtomicU32 = AtomicU32::new(0);
        let base = std::env::var_os("NOSH_LAB_DIR").map_or_else(
            || PathBuf::from("/var/tmp").join(format!("nosh-lab-{}", unsafe { libc::getuid() })),
            PathBuf::from,
        );
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let root = base.join(format!("{}-{number}", std::process::id()));
        let real = base.join(format!("{}-{number}.real", std::process::id()));
        std::fs::create_dir_all(&real)?;
        std::fs::create_dir_all(root.join(".config"))?;
        // What is copied from your home, only you can read.
        std::fs::set_permissions(&base, PermissionsExt::from_mode(0o700))?;
        std::fs::create_dir_all(root.join(".cache"))?;
        std::fs::create_dir_all(root.join("run"))?;
        Ok(Self {
            root,
            real,
            tools: Tools::get(&base)?,
            base,
            // The wizard of the first terminal would be in the way of every test.
            env: vec![("NOSH_FIRST".to_owned(), "0".to_owned())],
            args: Vec::new(),
            background: None,
            inside: Vec::new(),
        })
    }

    /// Like the home of whoever runs this: your own `.zshrc`, `.p10k.zsh` and
    /// `.zshrc.local`, copied, the same plugins in the same order, and nosh
    /// at the end of `.zshrc.local`, where it is loaded. Your files are only
    /// read. Without them (another machine), a `.zshrc` that loads what the
    /// system has. Every program of the machine is there by its name, and the
    /// harmless ones for real.
    pub fn like_yours() -> io::Result<Self> {
        let mut home = Self::empty()?;
        home.real(cage::HARMLESS)?;
        let machine = home.tools.machine()?;
        home.set(
            "PATH",
            &format!("{}:{}", home.real.display(), machine.display()),
        );
        let yours = std::env::var_os("NOSH_LAB_LIKE")
            .or_else(|| std::env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_default();
        match std::fs::read_to_string(yours.join(".zshrc")) {
            // Kali's own does not have a place for local things.
            Ok(text) if !text.contains(".zshrc.local") => {
                home.write(".zshrc", &format!("{text}\nsource ~/.zshrc.local\n"))?;
            }
            Ok(text) => home.write(".zshrc", &text)?,
            Err(_) => home.write(".zshrc", ZSHRC)?,
        }
        if let Ok(text) = std::fs::read_to_string(yours.join(".p10k.zsh")) {
            home.write(".p10k.zsh", &text)?;
        }
        // Copies: powerlevel10k writes next to itself.
        for dir in [".powerlevel10k", ".cache/gitstatus"] {
            if yours.join(dir).is_dir() {
                copy(&yours.join(dir), &home.path().join(dir))?;
            }
        }
        // It would download it from the network.
        let gitstatus = if home.path().join(".cache/gitstatus").is_dir() {
            ""
        } else {
            "typeset -g POWERLEVEL9K_DISABLE_GITSTATUS=true\n"
        };
        // Your own, except where it says which programs there are.
        let local = std::fs::read_to_string(yours.join(".zshrc.local")).unwrap_or_default();
        let sets_path = |line: &&str| {
            let line = line.trim_start();
            line.strip_prefix("export ")
                .unwrap_or(line)
                .starts_with("PATH=")
        };
        let local: String = local
            .lines()
            .filter(|l| !sets_path(l))
            .map(|l| format!("{l}\n"))
            .collect();
        home.write(
            ".zshrc.local",
            &format!("{local}{LAB_PATH}{gitstatus}source $NOSH_LAB_PLUGIN\n"),
        )?;
        Ok(home)
    }

    pub fn path(&self) -> &Path {
        &self.root
    }

    pub fn write(&self, name: &str, text: &str) -> io::Result<()> {
        let path = self.root.join(name);
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, text)
    }

    /// Adds lines at the end of a file.
    pub fn append(&self, name: &str, text: &str) -> io::Result<()> {
        let old = std::fs::read_to_string(self.root.join(name)).unwrap_or_default();
        self.write(name, &format!("{old}{text}"))
    }

    /// Real programs for the shells of this home, by name: only of the few that
    /// can do no harm. The rest of `PATH` stays as it was.
    pub fn real(&self, names: &[&str]) -> io::Result<()> {
        names.iter().try_for_each(|n| cage::real(&self.real, n))
    }

    /// A stand-in that does something: a script of `sh` in the `bin` of this
    /// home, before the others in its `PATH`.
    pub fn tool(&mut self, name: &str, does: &str) -> io::Result<()> {
        self.write(&format!("bin/{name}"), &format!("#!/bin/sh\n{does}\n"))?;
        let bin = self.root.join("bin");
        std::fs::set_permissions(bin.join(name), PermissionsExt::from_mode(0o755))?;
        let (bin, now) = (bin.to_string_lossy().into_owned(), self.search());
        if !now.split(':').any(|p| p == bin) {
            self.set("PATH", &format!("{bin}:{now}"));
        }
        Ok(())
    }

    /// The `PATH` of a shell here.
    fn search(&self) -> String {
        let own = self.env.iter().rev().find(|(name, _)| name == "PATH");
        own.map_or_else(
            || format!("{}:{}", self.real.display(), self.tools.names().display()),
            |(_, path)| path.clone(),
        )
    }

    pub fn set(&mut self, name: &str, value: &str) -> &mut Self {
        self.env.push((name.to_owned(), value.to_owned()));
        self
    }

    /// The command that starts a shell here.
    pub(crate) fn command(&self) -> io::Result<Command> {
        let mut command = self.program("zsh")?;
        command.args(&self.args).arg("-i");
        Ok(command)
    }

    /// A program of the machine as the lab starts one: a shell, or the
    /// terminal that will start it. Nothing of the caller's environment gets
    /// in, nothing gets out to a network, and `PATH` cannot have a folder that
    /// is not the lab's: an error if it does, or if the network cannot be
    /// closed.
    pub fn program(&self, name: &str) -> io::Result<Command> {
        let path = self.search();
        let out = |p: &&str| !Path::new(p).starts_with(&self.base) || p.contains("..");
        if let Some(out) = path.split(':').find(out) {
            return Err(io::Error::other(format!(
                "{out} is not a folder of the lab: its shells only have stand-ins"
            )));
        }
        let find = |name: &str| {
            cage::find(name).ok_or_else(|| io::Error::other(format!("there is no {name} here")))
        };
        let program = find(name)?;
        let (mut command, search) = match self.inside.split_first() {
            // What prepares the place is the lab's own, with the programs of
            // the machine. The shell does not get them.
            Some((first, rest)) => {
                let mut command = Command::new(find(first)?);
                command.args(rest).arg(find("env")?);
                command.arg(format!("PATH={path}")).arg(program);
                (command, cage::SYSTEM.join(":"))
            }
            None => (Command::new(program), path.clone()),
        };
        command
            .current_dir(&self.root)
            .env_clear()
            .env("HOME", &self.root)
            .env("ZDOTDIR", &self.root)
            .env("XDG_CONFIG_HOME", self.root.join(".config"))
            .env("XDG_CACHE_HOME", self.root.join(".cache"))
            .env("XDG_RUNTIME_DIR", self.root.join("run"))
            .env("XDG_SESSION_TYPE", "wayland")
            .env("NOSH_LAB_PATH", &path)
            .env("USER", "lab")
            .env("LANG", "C.UTF-8")
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor")
            .env("NOSH_BIN", crate::binary().unwrap_or_default())
            // Its index of files is of this home, not of all the machine.
            .env("NOSH_LOCATE_ROOTS", &self.root)
            .env("NOSH_LAB_PLUGIN", crate::repo().join("zsh/nosh.plugin.zsh"))
            .envs(self.env.iter().map(|(k, v)| (k, v)))
            .env("PATH", search);
        cage::close(&mut command)?;
        Ok(command)
    }

    /// Runs `nosh` with the environment a shell has here.
    pub fn nosh(&self, args: &[&str]) -> io::Result<String> {
        let shell = self.command()?;
        let mut command = Command::new(crate::binary().unwrap_or_default());
        command
            .args(args)
            .env_clear()
            .envs(shell.get_envs().filter_map(|(k, v)| Some((k, v?))))
            .env("PATH", self.search());
        cage::close(&mut command)?;
        let output = command.output()?;
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// The process number of the daemon of this home.
    pub fn daemon(&self) -> Option<i32> {
        let status = self.nosh(&["status"]).ok()?;
        let line = status.lines().find_map(|l| l.strip_prefix("pid "))?;
        line.parse().ok()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = self.nosh(&["quit"]);
        // The ones that make the index of files go on for a moment, and would
        // make the folder again. A `sleep` that a test left is not waited for.
        for _ in 0..40 {
            if !crate::shell::anyone(&self.root, ours) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        if std::env::var_os("NOSH_LAB_KEEP").is_none() {
            let _ = std::fs::remove_dir_all(&self.root);
            let _ = std::fs::remove_dir_all(&self.real);
        }
    }
}

/// Whether a process is of nosh itself.
fn ours(pid: i32) -> bool {
    let exe = std::fs::read_link(format!("/proc/{pid}/exe"));
    exe.is_ok_and(|exe| exe.file_name().is_some_and(|name| name == "nosh"))
}

fn copy(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            if entry.file_name() != ".git" {
                copy(&entry.path(), &target)?;
            }
        } else if kind.is_symlink() {
            std::os::unix::fs::symlink(std::fs::read_link(entry.path())?, target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// After whatever your files say of `PATH`: the two usual folders, which here are of
/// the temporary home, and the stand-ins.
const LAB_PATH: &str = "path=( ~/.local/bin ~/.cargo/bin ${(s.:.)NOSH_LAB_PATH} )\n";

/// The usual order, for homes without a `.zshrc`.
const ZSHRC: &str = r#"
PS1='> '
HISTFILE=~/.zsh_history HISTSIZE=1000 SAVEHIST=1000
setopt share_history
_load_first() {
  local f
  for f in "$@"; do
    [[ -r $f ]] && { source "$f"; return; }
  done
}
_load_first /usr/share/zsh/plugins/zsh-autosuggestions/zsh-autosuggestions.zsh \
            /usr/share/zsh-autosuggestions/zsh-autosuggestions.zsh
_load_first /usr/share/fzf/key-bindings.zsh /usr/share/doc/fzf/examples/key-bindings.zsh
_load_first /usr/share/zsh/plugins/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh \
            /usr/share/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh
unfunction _load_first
autoload -U compinit && compinit
[[ -f ~/.zshrc.local ]] && source ~/.zshrc.local
"#;
