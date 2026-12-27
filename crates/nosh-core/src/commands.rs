//! The programs in `PATH`, kept per folder and shared by every shell.

use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// How long a folder is trusted before its date is looked at again.
const TRUST: Duration = Duration::from_secs(1);

#[derive(Clone)]
struct Folder {
    changed: Option<SystemTime>,
    checked: Instant,
    names: Arc<[Box<str>]>,
}

/// Files that were looked at, whether they can run, and when.
type Looked = HashMap<PathBuf, (Instant, bool)>;

#[derive(Default)]
pub struct Commands {
    folders: Mutex<HashMap<PathBuf, Folder>>,
    looked: Mutex<Looked>,
}

impl Commands {
    /// Where `name` would run from.
    pub fn find(&self, path: &[PathBuf], name: &str) -> Option<PathBuf> {
        path.iter().find_map(|dir| {
            let names = self.names(dir);
            names.binary_search_by(|n| (**n).cmp(name)).ok()?;
            let file = dir.join(name);
            self.runs(&file).then_some(file)
        })
    }

    /// [`executable`], remembered as long as the names are: a line asks for
    /// the same ones with every key.
    fn runs(&self, file: &Path) -> bool {
        let mut looked = self.looked.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((when, runs)) = looked.get(file)
            && when.elapsed() < TRUST
        {
            return *runs;
        }
        let runs = executable(file);
        if looked.len() > 1024 {
            looked.clear();
        }
        looked.insert(file.to_owned(), (Instant::now(), runs));
        runs
    }

    /// Whether some program's name starts with `prefix`.
    pub fn any_with_prefix(&self, path: &[PathBuf], prefix: &str) -> bool {
        path.iter().any(|dir| {
            let names = self.names(dir);
            let at = names.partition_point(|n| &**n < prefix);
            names.get(at).is_some_and(|n| n.starts_with(prefix))
        })
    }

    /// Every program's name that starts with `prefix`, sorted, once each.
    pub fn with_prefix(&self, path: &[PathBuf], prefix: &str) -> Vec<String> {
        let mut found: Vec<String> = path
            .iter()
            .flat_map(|dir| {
                let names = self.names(dir);
                let at = names.partition_point(|n| &**n < prefix);
                names[at..]
                    .iter()
                    .take_while(|n| n.starts_with(prefix))
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
            })
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }

    /// Reads the folders now, so that the first keystroke does not have to.
    pub fn warm(&self, path: &[PathBuf]) {
        for dir in path {
            self.names(dir);
        }
    }

    fn names(&self, dir: &Path) -> Arc<[Box<str>]> {
        let known = self.lock().get(dir).cloned();
        if let Some(folder) = &known
            && folder.checked.elapsed() < TRUST
        {
            return folder.names.clone();
        }
        let changed = std::fs::metadata(dir).and_then(|m| m.modified()).ok();
        let names = match known {
            Some(folder) if folder.changed == changed => folder.names,
            _ => read(dir),
        };
        let folder = Folder {
            changed,
            checked: Instant::now(),
            names: names.clone(),
        };
        self.lock().insert(dir.to_owned(), folder);
        names
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<PathBuf, Folder>> {
        self.folders.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn read(dir: &Path) -> Arc<[Box<str>]> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Arc::from([]);
    };
    let mut names: Vec<Box<str>> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| !t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok().map(String::into_boxed_str))
        .collect();
    names.sort_unstable();
    names.into()
}

pub fn executable(file: &Path) -> bool {
    std::fs::metadata(file).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_are_found_by_name_and_by_prefix() {
        let dir = std::env::temp_dir().join(format!("nosh-commands-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("folder")).unwrap();
        for (name, mode) in [("nmap", 0o755), ("nmapfe", 0o755), ("notes", 0o644)] {
            let file = dir.join(name);
            std::fs::write(&file, "").unwrap();
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(mode)).unwrap();
        }
        let commands = Commands::default();
        let path = [PathBuf::from("/nowhere"), dir.clone(), dir.clone()];
        assert_eq!(commands.find(&path, "nmap"), Some(dir.join("nmap")));
        assert_eq!(commands.find(&path, "notes"), None, "not executable");
        assert_eq!(commands.find(&path, "folder"), None);
        assert!(commands.any_with_prefix(&path, "nm"));
        assert!(!commands.any_with_prefix(&path, "nn"));
        assert_eq!(commands.with_prefix(&path, "nma"), ["nmap", "nmapfe"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
