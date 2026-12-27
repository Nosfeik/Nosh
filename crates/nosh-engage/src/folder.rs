//! The engagements on disk: a folder each, of plain files.
//!
//! ```text
//! ~/.local/share/nosh/engagements/
//!   .current          the name of the one in force
//!   .loose.toml       the target and variables while there is none
//!   olmeca/
//!     engagement.toml targets, scope, variables, working directory
//!     log.tsv         the commands
//!     notes.tsv       the notes
//!     evidence.tsv    the entries of the log that are marked
//!     output/12.txt   what the command 12 wrote, when it was asked to be kept
//! ```
//!
//! The files are the truth: you can edit them, and a daemon in a container can
//! share them with the one of the host. Only their user can read them.

use crate::time::Stamp;
use nosh_config::section::Engage;
use std::collections::BTreeMap;
use std::fs::{DirBuilder, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use toml_edit::{Array, DocumentMut, Item, Table, Value, value};

const FILE: &str = "engagement.toml";
const LOOSE: &str = ".loose.toml";
const CURRENT: &str = ".current";

#[derive(Debug, Clone)]
pub struct Folder {
    root: PathBuf,
}

/// What `engagement.toml` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Engagement {
    pub created: String,
    /// Where the work is.
    pub dir: PathBuf,
    pub target: Option<String>,
    pub targets: Vec<String>,
    /// Addresses, networks and names; `!` before what cannot be touched. Any
    /// other text is a note.
    pub scope: Vec<String>,
    pub vars: BTreeMap<String, String>,
    /// Whether the commands are being written down.
    pub log: bool,
}

impl Default for Engagement {
    fn default() -> Self {
        Self {
            created: String::new(),
            dir: PathBuf::new(),
            target: None,
            targets: Vec::new(),
            scope: Vec::new(),
            vars: BTreeMap::new(),
            log: true,
        }
    }
}

impl Folder {
    pub fn new(root: PathBuf) -> Self {
        Self { root }
    }

    /// Where `$NOSH_ENGAGEMENTS` or the settings say, else in the user's data.
    /// The variable is the one of this process: all the shells of a daemon
    /// work on the same engagement. `None` without a home.
    pub fn find(settings: &Engage) -> Option<Self> {
        let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
        let own = set("NOSH_ENGAGEMENTS").and_then(|p| p.into_string().ok());
        if let Some(path) = own.as_ref().or(settings.engagements.as_ref()) {
            return expand(path).map(Self::new);
        }
        let data = set("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| Some(PathBuf::from(set("HOME")?).join(".local/share")))?;
        Some(Self::new(data.join("nosh/engagements")))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The folder of an engagement. The one without a name has only a file.
    pub fn of(&self, name: &str) -> PathBuf {
        self.root.join(name)
    }

    pub fn file(&self, name: &str) -> PathBuf {
        if name.is_empty() {
            self.root.join(LOOSE)
        } else {
            self.root.join(name).join(FILE)
        }
    }

    pub fn current_file(&self) -> PathBuf {
        self.root.join(CURRENT)
    }

    /// The name of the one in force; empty when there is none.
    pub fn current(&self) -> String {
        std::fs::read_to_string(self.current_file())
            .map(|name| name.trim().to_owned())
            .ok()
            .filter(|name| good_name(name) && self.exists(name))
            .unwrap_or_default()
    }

    pub fn set_current(&self, name: &str) -> io::Result<()> {
        if name.is_empty() {
            return match std::fs::remove_file(self.current_file()) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            };
        }
        self.prepare(&self.root)?;
        write(&self.current_file(), &format!("{name}\n"))
    }

    pub fn exists(&self, name: &str) -> bool {
        self.file(name).is_file()
    }

    /// All of them, by name.
    pub fn names(&self) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.root) else {
            return Vec::new();
        };
        let mut names: Vec<String> = entries
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|name| good_name(name) && self.exists(name))
            .collect();
        names.sort();
        names
    }

    /// One that has no file yet is an empty one. `Err` says what is wrong
    /// with the file, and where.
    pub fn read(&self, name: &str) -> Result<Engagement, String> {
        Ok(read(&self.document(name)?))
    }

    fn document(&self, name: &str) -> Result<DocumentMut, String> {
        let path = self.file(name);
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        text.parse::<DocumentMut>().map_err(|e| {
            let at = e.span().map_or(0, |s| s.start);
            let line = text.get(..at).map_or(0, |t| t.matches('\n').count()) + 1;
            let reason = e.message().lines().next().unwrap_or_default().to_owned();
            format!("{}:{line}: {reason}", path.display())
        })
    }

    pub fn create(&self, name: &str, dir: &Path) -> Result<Engagement, String> {
        self.prepare(&self.of(name)).map_err(|e| e.to_string())?;
        self.edit(name, |e| {
            e.created = Stamp::now().text();
            e.dir = dir.to_owned();
        })
    }

    /// Changes the file. Only what changes is touched: the comments, the order
    /// and what nosh does not know stay.
    pub fn edit(
        &self,
        name: &str,
        change: impl FnOnce(&mut Engagement),
    ) -> Result<Engagement, String> {
        let say = |e: io::Error| format!("{}: {e}", self.root.display());
        self.prepare(&self.root).map_err(say)?;
        let lock = private()
            .create(true)
            .truncate(false)
            .open(self.root.join(".lock"))
            .map_err(say)?;
        lock.lock().map_err(say)?;
        let mut document = self.document(name)?;
        let before = read(&document);
        let mut after = before.clone();
        change(&mut after);
        if after != before || !self.exists(name) {
            put(&mut document, &before, &after);
            write(&self.file(name), &document.to_string()).map_err(say)?;
        }
        Ok(after)
    }

    pub fn remove(&self, name: &str) -> io::Result<()> {
        if !good_name(name) || !self.exists(name) {
            return Err(io::Error::from(io::ErrorKind::NotFound));
        }
        std::fs::remove_dir_all(self.of(name))
    }

    pub fn prepare(&self, dir: &Path) -> io::Result<()> {
        DirBuilder::new().recursive(true).mode(0o700).create(dir)
    }
}

/// A name that is safe as a folder: letters, digits, `-`, `_` and `.`, and not
/// a hidden one.
pub fn good_name(name: &str) -> bool {
    (1..=64).contains(&name.len())
        && !name.starts_with(['.', '-'])
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// A name for a variable of the shell, not one that the shell itself needs.
pub fn good_variable(name: &str) -> bool {
    const THEIRS: &[&str] = &[
        "PATH", "HOME", "PWD", "OLDPWD", "SHELL", "USER", "LOGNAME", "TERM", "UID", "EUID", "GID",
        "EGID", "USERNAME", "IFS", "PS1", "PROMPT", "RPROMPT", "ZDOTDIR", "FPATH", "SHLVL",
        "SECONDS", "RANDOM", "LINENO", "HISTFILE", "HISTSIZE", "SAVEHIST", "DISPLAY", "ENV",
        "BASH_ENV",
    ];
    name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && !THEIRS.contains(&name)
        && !["NOSH_", "ZSH_", "LD_", "XDG_", "_"]
            .iter()
            .any(|p| name.starts_with(p))
}

/// `~/x` as a path. `None` when it is not one.
pub fn expand(path: &str) -> Option<PathBuf> {
    match path.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => {
            let home = std::env::var_os("HOME").filter(|h| !h.is_empty())?;
            Some(PathBuf::from(home).join(rest.trim_start_matches('/')))
        }
        Some(_) => None,
        None => path.starts_with('/').then(|| PathBuf::from(path)),
    }
}

/// How every file here is opened: nobody else can read it.
pub fn private() -> OpenOptions {
    let mut options = File::options();
    options.write(true).mode(0o600);
    options
}

/// Writes a file whole or not at all. When it is a link, what changes is the
/// file it points to.
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let mut draft = target.clone().into_os_string();
    draft.push(format!(".{}", std::process::id()));
    let draft = PathBuf::from(draft);
    let written = private()
        .create(true)
        .truncate(true)
        .open(&draft)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            std::fs::rename(&draft, &target)
        });
    if written.is_err() {
        let _ = std::fs::remove_file(&draft);
    }
    written
}

fn read(document: &DocumentMut) -> Engagement {
    let text = |key: &str| document.get(key).and_then(Item::as_str).map(str::to_owned);
    let list = |key: &str| {
        document
            .get(key)
            .and_then(Item::as_array)
            .map(|a| a.iter().filter_map(Value::as_str).map(str::to_owned))
            .map(|texts| texts.filter(|t| !t.trim().is_empty()).collect())
            .unwrap_or_default()
    };
    let vars = document
        .get("vars")
        .and_then(Item::as_table_like)
        .map(|table| {
            let pairs = table.iter().filter_map(|(name, item)| {
                // `LPORT = 4444` without quotes is what anyone would write.
                let text = match item.as_value()? {
                    Value::String(text) => text.value().clone(),
                    Value::Integer(number) => number.value().to_string(),
                    _ => return None,
                };
                Some((name.to_owned(), text))
            });
            pairs.filter(|(name, _)| good_variable(name)).collect()
        });
    Engagement {
        created: text("created").unwrap_or_default(),
        dir: text("dir").and_then(|d| expand(&d)).unwrap_or_default(),
        target: text("target").filter(|t| !t.trim().is_empty()),
        targets: list("targets"),
        scope: list("scope"),
        vars: vars.unwrap_or_default(),
        log: document.get("log").and_then(Item::as_bool).unwrap_or(true),
    }
}

fn put(document: &mut DocumentMut, before: &Engagement, after: &Engagement) {
    let root = document.as_table_mut();
    if after.created != before.created {
        set(root, "created", after.created.as_str());
    }
    if after.dir != before.dir {
        set(root, "dir", after.dir.to_string_lossy().into_owned());
    }
    if after.log != before.log {
        set(root, "log", after.log);
    }
    if after.target != before.target {
        match &after.target {
            Some(target) => set(root, "target", target.as_str()),
            None => {
                root.remove("target");
            }
        }
    }
    put_list(root, "targets", &after.targets);
    put_list(root, "scope", &after.scope);
    if after.vars != before.vars {
        let vars = root
            .entry("vars")
            .or_insert_with(|| Item::Table(Table::new()));
        let Some(vars) = vars.as_table_like_mut() else {
            return;
        };
        for name in before.vars.keys().filter(|n| !after.vars.contains_key(*n)) {
            vars.remove(name);
        }
        for (name, text) in &after.vars {
            if before.vars.get(name) != Some(text) {
                vars.insert(name, value(text.as_str()));
            }
        }
    }
}

/// Keeps the comment beside the value.
fn set(root: &mut Table, key: &str, new: impl Into<Value>) {
    let mut new = new.into();
    if let Some(old) = root.get(key).and_then(Item::as_value) {
        *new.decor_mut() = old.decor().clone();
    }
    root[key] = value(new);
}

/// One text per line, and the ones that stay keep their comments.
fn put_list(root: &mut Table, key: &str, after: &[String]) {
    if root.get(key).and_then(Item::as_array).is_none() {
        if after.is_empty() {
            return;
        }
        let mut list = Array::new();
        list.set_trailing("\n");
        list.set_trailing_comma(true);
        root[key] = value(list);
    }
    let Some(list) = root.get_mut(key).and_then(Item::as_array_mut) else {
        return;
    };
    list.retain(|v| v.as_str().is_none_or(|t| after.iter().any(|a| a == t)));
    for text in after {
        if !list.iter().any(|v| v.as_str() == Some(text)) {
            let mut new = Value::from(text.as_str());
            new.decor_mut().set_prefix("\n  ");
            list.push_formatted(new);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn temporary(name: &str) -> Folder {
        let dir = std::env::temp_dir().join(format!("nosh-engage-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Folder::new(dir)
    }

    #[test]
    fn an_engagement_is_a_file_you_can_edit() {
        let folder = temporary("edit");
        assert_eq!(folder.names(), [""; 0]);
        folder.create("olmeca", Path::new("/work/olmeca")).unwrap();
        let after = folder
            .edit("olmeca", |e| {
                e.target = Some("10.10.11.42".to_owned());
                e.targets = vec!["10.10.11.42".to_owned(), "portal.olmeca.htb".to_owned()];
                e.scope = vec!["10.10.11.0/24".to_owned()];
                e.vars.insert("DOMAIN".to_owned(), "olmeca.htb".to_owned());
            })
            .unwrap();
        assert_eq!(folder.read("olmeca").unwrap(), after);
        let text = std::fs::read_to_string(folder.file("olmeca")).unwrap();
        let rest = text.split_once('\n').unwrap().1;
        assert_eq!(
            rest,
            "dir = \"/work/olmeca\"\ntarget = \"10.10.11.42\"\ntargets = [\n  \"10.10.11.42\",\n  \
             \"portal.olmeca.htb\",\n]\nscope = [\n  \"10.10.11.0/24\",\n]\n\n[vars]\nDOMAIN = \"olmeca.htb\"\n"
        );

        // By hand: a comment, a number without quotes, a key that is not of nosh.
        let text = text
            .replace("  \"portal", "  # the front\n  \"portal")
            .replace(
                "[vars]",
                "contact = \"Ana\"\n\n[vars]\nLPORT = 4444\nPATH = \"/x\"",
            );
        std::fs::write(folder.file("olmeca"), &text).unwrap();
        let after = folder
            .edit("olmeca", |e| {
                assert_eq!(e.vars["LPORT"], "4444");
                assert!(!e.vars.contains_key("PATH"));
                e.targets.push("10.10.11.7".to_owned());
                e.targets.retain(|t| t != "10.10.11.42");
                e.vars.remove("DOMAIN");
                e.log = false;
            })
            .unwrap();
        assert_eq!(after.targets, ["portal.olmeca.htb", "10.10.11.7"]);
        let text = std::fs::read_to_string(folder.file("olmeca")).unwrap();
        for kept in [
            "# the front",
            "contact = \"Ana\"",
            "LPORT = 4444",
            "PATH",
            "log = false",
        ] {
            assert!(text.contains(kept), "{kept} is gone:\n{text}");
        }
        assert!(!text.contains("DOMAIN"));
        assert_eq!(folder.read("olmeca").unwrap(), after);
        std::fs::remove_dir_all(folder.root()).unwrap();
    }

    #[test]
    fn a_broken_file_is_not_written_over() {
        let folder = temporary("broken");
        folder.create("x", Path::new("/")).unwrap();
        std::fs::write(folder.file("x"), "dir = \"/\"\ntargets = [\n").unwrap();
        let error = folder.edit("x", |e| e.log = false).unwrap_err();
        assert!(error.contains("engagement.toml:"), "{error}");
        assert_eq!(
            std::fs::read_to_string(folder.file("x")).unwrap(),
            "dir = \"/\"\ntargets = [\n"
        );
        std::fs::remove_dir_all(folder.root()).unwrap();
    }

    #[test]
    fn the_one_in_force() {
        let folder = temporary("current");
        assert_eq!(folder.current(), "");
        folder.create("a", Path::new("/")).unwrap();
        folder.create("b", Path::new("/")).unwrap();
        folder.set_current("b").unwrap();
        assert_eq!(folder.current(), "b");
        assert_eq!(folder.names(), ["a", "b"]);
        folder.remove("b").unwrap();
        assert_eq!(folder.current(), "", "it is not there any more");
        folder.set_current("").unwrap();
        folder.set_current("").unwrap();
        assert!(folder.remove("../x").is_err());
        std::fs::remove_dir_all(folder.root()).unwrap();
    }

    #[test]
    fn nobody_else_can_read_them() {
        use std::os::unix::fs::PermissionsExt;
        let folder = temporary("modes");
        folder.create("x", Path::new("/")).unwrap();
        let mode = |p: PathBuf| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(folder.of("x")), 0o700);
        assert_eq!(mode(folder.file("x")), 0o600);
        std::fs::remove_dir_all(folder.root()).unwrap();
    }

    #[test]
    fn names() {
        for good in ["olmeca", "banco-2026", "Año_Nuevo", "acme.corp"] {
            assert!(good_name(good), "{good}");
        }
        for bad in ["", ".x", "-x", "a/b", "..", "a b", "x\n"] {
            assert!(!good_name(bad), "{bad:?}");
        }
        assert!(good_variable("DC_IP") && !good_variable("PATH") && !good_variable("1A"));
        assert!(!good_variable("LD_PRELOAD") && !good_variable("a-b"));
    }
}
