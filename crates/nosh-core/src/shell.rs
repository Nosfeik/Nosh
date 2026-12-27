//! What the daemon knows of one shell, told by the shell itself: `hello` and
//! `context` carry pairs of key and value, `var` the variables asked for.

use nosh_config::Depth;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;

/// A variable of the shell, as far as the daemon was told.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Var {
    Unset,
    /// Set. The value is there only when the shell chose to tell it (a path,
    /// or one of the session's variables); a password is just "set".
    Set(Option<String>),
}

#[derive(Debug, Clone)]
pub struct Shell {
    pub cwd: PathBuf,
    pub home: PathBuf,
    pub path: Vec<PathBuf>,
    pub aliases: HashMap<String, String>,
    pub global_aliases: HashSet<String>,
    pub suffix_aliases: HashSet<String>,
    pub functions: HashSet<String>,
    pub builtins: HashSet<String>,
    pub named_dirs: HashMap<String, String>,
    pub vars: HashMap<String, Var>,
    /// zsh options that are on, of those that change how a line reads.
    pub options: HashSet<String>,
    /// Offsets are counted in characters (`true`) or in bytes: a shell in the
    /// C locale, as many containers have, edits bytes.
    pub multibyte: bool,
    pub depth: Depth,
    /// The background of the terminal, as it answered (`rgb:1616/1818/1d1d`)
    /// or as `$COLORFGBG` says; empty when it is not known.
    pub background: String,
    /// The shell's `NOSH_*` variables that go over the settings file, by the
    /// name of the key: `accent`, `pieces`, `styles.ip`.
    pub variables: BTreeMap<String, String>,
    /// Raised with every change, so that things built from the shell's state
    /// (a theme) know when to be built again.
    pub generation: u64,
    /// Any key this struct has no field for. A feature that needs one more
    /// thing from the shell sends it in `context` and reads it here.
    pub extra: BTreeMap<String, Vec<u8>>,
}

impl Default for Shell {
    fn default() -> Self {
        Self {
            cwd: PathBuf::from("/"),
            home: PathBuf::from("/"),
            path: Vec::new(),
            aliases: HashMap::new(),
            global_aliases: HashSet::new(),
            suffix_aliases: HashSet::new(),
            functions: HashSet::new(),
            builtins: HashSet::new(),
            named_dirs: HashMap::new(),
            vars: HashMap::new(),
            options: HashSet::new(),
            multibyte: true,
            depth: Depth::default(),
            background: String::new(),
            variables: BTreeMap::new(),
            generation: 0,
            extra: BTreeMap::new(),
        }
    }
}

impl Shell {
    /// Takes the pairs of a `hello` or a `context`.
    pub fn apply(&mut self, pairs: &[Vec<u8>]) {
        for [key, value] in pairs.as_chunks().0 {
            if let Ok(key) = std::str::from_utf8(key) {
                self.set(key, value);
            }
        }
        self.generation += 1;
    }

    fn set(&mut self, key: &str, value: &[u8]) {
        let text = || String::from_utf8_lossy(value).into_owned();
        match key {
            "cwd" => self.cwd = path(value),
            "home" => self.home = path(value),
            "path" => {
                self.path = value
                    .split(|b| *b == b':')
                    .filter(|p| p.first() == Some(&b'/'))
                    .map(path)
                    .collect();
            }
            "aliases" => self.aliases = pairs(value).collect(),
            "galiases" => self.global_aliases = list(value).collect(),
            "saliases" => self.suffix_aliases = list(value).collect(),
            "functions" => self.functions = list(value).collect(),
            "builtins" => self.builtins = list(value).collect(),
            "named-dirs" => self.named_dirs = pairs(value).collect(),
            "options" => self.options = list(value).collect(),
            "multibyte" => self.multibyte = value != b"0",
            "depth" => self.depth = Depth::parse(&text()),
            "background" => self.background = text(),
            "variables" => self.variables = pairs(value).collect(),
            _ => {
                self.extra.insert(key.to_owned(), value.to_vec());
            }
        }
    }

    /// Takes a `var` frame: name, `0` (unset), `1` (set) or `=` (set, and the
    /// value follows), value.
    pub fn apply_vars(&mut self, fields: &[Vec<u8>]) {
        for [name, state, value] in fields.as_chunks().0 {
            let name = String::from_utf8_lossy(name).into_owned();
            let state = match state.as_slice() {
                b"0" => Var::Unset,
                b"=" => Var::Set(Some(String::from_utf8_lossy(value).into_owned())),
                _ => Var::Set(None),
            };
            self.vars.insert(name, state);
        }
    }
}

fn path(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStrExt;
    PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
}

/// A list joined with NUL.
fn list(value: &[u8]) -> impl Iterator<Item = String> + '_ {
    value
        .split(|b| *b == 0)
        .filter(|v| !v.is_empty())
        .map(|v| String::from_utf8_lossy(v).into_owned())
}

/// Names and values, all joined with NUL.
fn pairs(value: &[u8]) -> impl Iterator<Item = (String, String)> + '_ {
    let mut parts = value.split(|b| *b == 0);
    std::iter::from_fn(move || {
        let name = parts.next().filter(|n| !n.is_empty())?;
        let value = parts.next()?;
        Some((
            String::from_utf8_lossy(name).into_owned(),
            String::from_utf8_lossy(value).into_owned(),
        ))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apply(shell: &mut Shell, pairs: &[(&str, &str)]) {
        let fields: Vec<Vec<u8>> = pairs
            .iter()
            .flat_map(|(k, v)| [k.as_bytes().to_vec(), v.as_bytes().to_vec()])
            .collect();
        shell.apply(&fields);
    }

    #[test]
    fn the_context_fills_the_shell() {
        let mut shell = Shell::default();
        apply(
            &mut shell,
            &[
                ("cwd", "/home/x"),
                ("path", "/usr/bin:relative::/bin"),
                ("aliases", "ls\0lsd --group-dirs=first\0e\0\0"),
                ("functions", "y\0fzf-lovely"),
                ("multibyte", "0"),
                ("depth", "256"),
                ("tunnel", "10.10.14.2"),
            ],
        );
        assert_eq!(shell.cwd, PathBuf::from("/home/x"));
        assert_eq!(
            shell.path,
            vec![PathBuf::from("/usr/bin"), PathBuf::from("/bin")]
        );
        assert_eq!(shell.aliases["ls"], "lsd --group-dirs=first");
        assert_eq!(shell.aliases["e"], "");
        assert!(shell.functions.contains("fzf-lovely"));
        assert!(!shell.multibyte);
        assert_eq!(shell.depth, Depth::Ansi256);
        assert_eq!(shell.extra["tunnel"], b"10.10.14.2");
        assert_eq!(shell.generation, 1);
    }

    #[test]
    fn a_secret_is_only_known_to_be_set() {
        let mut shell = Shell::default();
        let fields: Vec<Vec<u8>> = [
            "PASS",
            "1",
            "",
            "WL",
            "=",
            "/usr/share/wordlists",
            "NO",
            "0",
            "",
        ]
        .iter()
        .map(|f| f.as_bytes().to_vec())
        .collect();
        shell.apply_vars(&fields);
        assert_eq!(shell.vars["PASS"], Var::Set(None));
        assert_eq!(
            shell.vars["WL"],
            Var::Set(Some("/usr/share/wordlists".to_owned()))
        );
        assert_eq!(shell.vars["NO"], Var::Unset);
    }
}
