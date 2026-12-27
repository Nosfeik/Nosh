//! What a piece can look at. Everything here is a copy or can be shared, so
//! that a slow one takes it to another thread.

pub mod cloud;
pub mod formats;
pub mod language;

use super::Kind;
use nosh_config::section::Own;
use nosh_config::section::piece::Show;
use nosh_core::Shared;
use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

/// The shell, the same for all of its pieces.
pub struct Here {
    pub cwd: PathBuf,
    pub home: PathBuf,
    pub path: Vec<PathBuf>,
    /// Thousandths of a second the last command took.
    pub ran: Option<u64>,
    /// From how many seconds on that is worth saying.
    pub slow: u32,
    pub shared: Arc<Shared>,
    pub files: Arc<Files>,
}

/// What one piece sees.
pub struct Around {
    pub here: Arc<Here>,
    pub(super) kind: &'static Kind,
    /// The variables it asked for that are set.
    pub(super) vars: BTreeMap<String, String>,
    pub(super) own: Own,
    /// It can wait for a disk that may take long to answer.
    pub(super) patient: bool,
}

impl Around {
    /// `vars`: all that the shell has told.
    pub fn new(
        here: &Arc<Here>,
        kind: &'static Kind,
        vars: &BTreeMap<String, String>,
        own: Option<&Own>,
        patient: bool,
    ) -> Self {
        let told = |name: &&str| Some(((*name).to_owned(), vars.get(*name)?.clone()));
        Self {
            here: here.clone(),
            kind,
            vars: kind
                .vars
                .iter()
                .copied()
                .chain(own.and_then(|own| own.get("var")))
                .filter_map(|name| told(&name))
                .collect(),
            own: own.cloned().unwrap_or_default(),
            patient,
        }
    }

    pub fn cwd(&self) -> &Path {
        &self.here.cwd
    }

    /// A variable of the shell, of the ones the piece says it reads. One that
    /// is empty is as if it was not set.
    pub fn var(&self, name: &str) -> Option<&str> {
        debug_assert!(self.kind.vars.contains(&name), "{name} is not in `vars`");
        self.vars
            .get(name)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }

    /// The variable the settings name in the option `var`.
    pub fn named(&self) -> Option<&str> {
        let name = self.option("var");
        self.vars
            .get(name)
            .map(String::as_str)
            .filter(|v| !v.is_empty())
    }

    /// An option of its own: what the settings say, if it makes sense, or its
    /// usual value.
    pub fn option(&self, name: &str) -> &str {
        let Some(option) = self.kind.options.iter().find(|o| o.name == name) else {
            debug_assert!(false, "{name} is not in `options`");
            return "";
        };
        let said = self.own.get(name).filter(|text| option.accepts(text));
        said.unwrap_or(option.usual)
    }

    pub fn on(&self, name: &str) -> bool {
        self.option(name) == "true"
    }

    pub fn number(&self, name: &str) -> u32 {
        self.option(name).parse().unwrap_or(0)
    }

    /// `show = "always"`: it is wanted also with nothing special to say.
    pub fn always(&self) -> bool {
        self.own.show() == Some(Show::Always)
    }

    /// The text of a small file, remembered until it changes.
    pub fn read(&self, path: &Path) -> Option<Arc<str>> {
        if !self.patient && self.here.shared.disk.slow(path) {
            return None;
        }
        self.here.files.read(path)
    }

    /// The nearest file with this name, here or in a folder above.
    pub fn up(&self, name: &str) -> Option<PathBuf> {
        if !self.patient && self.here.shared.disk.slow(self.cwd()) {
            return None;
        }
        let mut each = self.cwd().ancestors().map(|folder| folder.join(name));
        each.find(|file| file.exists())
    }

    /// The first of these files there is, the nearest folder first.
    pub fn nearest(&self, names: &[&str]) -> Option<PathBuf> {
        if names.is_empty() || !self.patient && self.here.shared.disk.slow(self.cwd()) {
            return None;
        }
        let mut each = self.cwd().ancestors();
        each.find_map(|folder| {
            let mut files = names.iter().map(|name| folder.join(name));
            files.find(|file| file.exists())
        })
    }

    /// Whether this very folder has a file that ends like one of these. In a
    /// folder of thousands, only the first ones are looked at.
    pub fn ends(&self, ends: &[&str]) -> bool {
        if ends.is_empty() || !self.patient && self.here.shared.disk.slow(self.cwd()) {
            return false;
        }
        let files = std::fs::read_dir(self.cwd()).into_iter().flatten();
        files.take(LOOKED).flatten().any(|file| {
            let name = file.file_name();
            let end = name.to_str().and_then(|n| n.rsplit_once('.'));
            end.is_some_and(|(name, end)| !name.is_empty() && ends.contains(&end))
        })
    }

    /// The text of a file that can be big or have secrets among what is wanted
    /// of it: nobody remembers it.
    pub fn glance(&self, path: &Path) -> Option<String> {
        if !self.patient && self.here.shared.disk.slow(path) {
            return None;
        }
        let meta = std::fs::metadata(path).ok()?;
        if !meta.is_file() || meta.len() > HUGE {
            return None;
        }
        let mut bytes = Vec::new();
        let file = std::fs::File::open(path).ok()?;
        file.take(HUGE).read_to_end(&mut bytes).ok()?;
        Some(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// A path as it is written in a variable or in a file: `~/x`, `$HOME/x`.
    pub fn path(&self, text: &str) -> PathBuf {
        let home = ["~", "$HOME", "${HOME}"];
        let rest = home.iter().find_map(|home| text.strip_prefix(home));
        match rest.filter(|rest| rest.is_empty() || rest.starts_with('/')) {
            Some(rest) => self.home().join(rest.trim_start_matches('/')),
            None => self.cwd().join(text),
        }
    }

    pub fn home(&self) -> &Path {
        &self.here.home
    }

    /// Where a command would run from. It is never run: what a program says of
    /// itself has to be found in its files.
    pub fn program(&self, name: &str) -> Option<PathBuf> {
        self.here.shared.commands.find(&self.here.path, name)
    }
}

/// More than this is not a file of settings.
const BIG: u64 = 64 << 10;
/// Nor is this a kubeconfig, with all of its certificates.
const HUGE: u64 = 4 << 20;
/// Files of a folder looked at to know what it is of.
const LOOKED: usize = 512;
/// Files remembered at most.
const MOST: usize = 256;

/// When a file last changed and its size, and its text.
type Known = (SystemTime, u64, Arc<str>);

/// The files the pieces read.
#[derive(Default)]
pub struct Files {
    known: Mutex<HashMap<PathBuf, Known>>,
}

impl Files {
    fn read(&self, path: &Path) -> Option<Arc<str>> {
        let meta = std::fs::metadata(path).ok()?;
        // A pipe or a device would never end.
        if !meta.is_file() || meta.len() > BIG {
            return None;
        }
        let mark = (meta.modified().ok()?, meta.len());
        let lock = || self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((when, size, text)) = lock().get(path)
            && (*when, *size) == mark
        {
            return Some(text.clone());
        }
        let mut bytes = Vec::new();
        let file = std::fs::File::open(path).ok()?;
        file.take(BIG).read_to_end(&mut bytes).ok()?;
        let text: Arc<str> = String::from_utf8_lossy(&bytes).into();
        let mut known = lock();
        if known.len() >= MOST {
            known.clear();
        }
        known.insert(path.to_owned(), (mark.0, mark.1, text.clone()));
        Some(text)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::piece::{Does, Said, kind};
    use nosh_config::section::Piece;

    /// What a piece says in a folder, with some variables and settings
    /// (`name=value` both), as its test asks it.
    pub fn says(piece: Piece, cwd: &Path, vars: &[&str], own: &[&str]) -> Option<Said> {
        says_after(piece, cwd, vars, own, None)
    }

    pub fn says_after(
        piece: Piece,
        cwd: &Path,
        vars: &[&str],
        own: &[&str],
        ran: Option<u64>,
    ) -> Option<Said> {
        let pair = |text: &&str| {
            let (name, value) = text.split_once('=').unwrap();
            (name.to_owned(), value.to_owned())
        };
        let vars: BTreeMap<String, String> = vars.iter().map(pair).collect();
        let mut said = Own::default();
        for (name, value) in own.iter().map(pair) {
            said.set(&name, Some(&value));
        }
        let path = vars.get("PATH").cloned().unwrap_or_default();
        let here = Arc::new(Here {
            cwd: cwd.to_owned(),
            home: vars.get("HOME").map_or("/home/x".into(), PathBuf::from),
            path: std::env::split_paths(&path).collect(),
            ran,
            slow: 10,
            shared: Arc::new(Shared::new(None)),
            files: Arc::default(),
        });
        let kind = kind(piece);
        match kind.does {
            Does::Find(find) => find(&Around::new(&here, kind, &vars, Some(&said), true)),
            Does::Draw(_) => panic!("it draws itself"),
        }
    }

    /// A folder of a test, that goes away with it.
    pub struct Folder(PathBuf);

    impl Folder {
        pub fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("nosh-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).unwrap();
            Self(folder)
        }

        pub fn at(&self, path: &str) -> PathBuf {
            self.0.join(path)
        }

        pub fn write(&self, path: &str, text: impl AsRef<[u8]>) {
            let path = self.at(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }

        /// A program that would say it was run.
        pub fn program(&self, path: &str) {
            self.write(path, "#!/bin/sh\ntouch \"$0.ran\"\n");
            let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
            std::fs::set_permissions(self.at(path), mode).unwrap();
        }

        pub fn link(&self, path: &str, to: &str) {
            let path = self.at(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::os::unix::fs::symlink(to, path).unwrap();
        }

        /// What a piece says in one of its folders. `@` in a variable is the
        /// folder of the test, which is also the home.
        pub fn says(&self, piece: Piece, cwd: &str, vars: &[&str], own: &[&str]) -> Option<Said> {
            let root = self.0.display().to_string();
            let mut all = vec![format!("HOME={root}")];
            all.extend(vars.iter().map(|var| var.replace('@', &root)));
            let vars: Vec<&str> = all.iter().map(String::as_str).collect();
            says(piece, &self.at(cwd), &vars, own)
        }

        /// The same, only the text.
        pub fn text(&self, piece: Piece, cwd: &str, vars: &[&str]) -> Option<String> {
            self.says(piece, cwd, vars, &[]).map(|said| said.text)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_file_is_read_again_when_it_changes() {
        let dir = std::env::temp_dir().join(format!("nosh-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("x");
        let files = Files::default();
        assert_eq!(files.read(&file), None);
        std::fs::write(&file, "one").unwrap();
        assert_eq!(files.read(&file).as_deref(), Some("one"));
        std::fs::write(&file, "two and more").unwrap();
        assert_eq!(files.read(&file).as_deref(), Some("two and more"));
        assert_eq!(files.read(Path::new("/dev/zero")), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
