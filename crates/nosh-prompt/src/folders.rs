//! The path of the shell: which folders are not to be cut, and how little of
//! the others tells them from the ones beside them.

use crate::facts::{Folder, Part, Place};
use nosh_core::disk::Disk;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;

/// A folder with one of these is a project: its name stays whole.
const ANCHORS: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    ".bzr",
    ".citc",
    "CVS",
    ".terraform",
    ".shorten_folder_marker",
    ".tool-versions",
    ".node-version",
    ".python-version",
    ".go-version",
    ".ruby-version",
    ".lua-version",
    ".java-version",
    ".perl-version",
    ".php-version",
    "Cargo.toml",
    "composer.json",
    "go.mod",
    "package.json",
    "stack.yaml",
];

/// A folder with more than this is not read: it would take long, and nobody
/// has hundreds of folders on the way to the work.
const MOST: usize = 5000;

#[derive(Clone)]
struct Seen {
    changed: Option<SystemTime>,
    folders: Arc<[String]>,
    anchor: bool,
    /// Too big to know what is in it.
    cut: bool,
}

/// What is in each folder of the way, read again only when it changes.
#[derive(Default)]
pub struct Folders {
    seen: Mutex<HashMap<PathBuf, Seen>>,
}

impl Folders {
    /// `whole`: folders whose name is not to be cut besides the usual ones (a
    /// repository, the engagement's).
    pub fn folder(&self, cwd: &Path, home: &Path, whole: &[&Path], disk: &Disk) -> Folder {
        let (first, base, rest) = match cwd.strip_prefix(home) {
            Ok(rest) if home != Path::new("/") => ("~", home, rest),
            _ => ("", Path::new("/"), cwd.strip_prefix("/").unwrap_or(cwd)),
        };
        let slow = disk.slow(cwd);
        let mut parts = vec![Part {
            name: first.to_owned(),
            short: None,
            anchor: true,
        }];
        let names: Vec<&OsStr> = rest.iter().collect();
        let mut path = base.to_owned();
        for (at, name) in names.iter().enumerate() {
            let parent = path.clone();
            path.push(name);
            let name = name.to_string_lossy().into_owned();
            let last = at + 1 == names.len();
            let anchor =
                last || whole.contains(&path.as_path()) || (!slow && self.look(&path).anchor);
            let short = if anchor || slow {
                None
            } else {
                let beside = self.look(&parent);
                (!beside.cut).then(|| shortest(&name, &beside.folders))
            };
            parts.push(Part {
                short: short.filter(|s| s.len() < name.len()),
                name,
                anchor,
            });
        }
        if parts.len() == 1 && first.is_empty() {
            // Only `/`: two empty names with it between them.
            parts.push(Part::default());
        }
        let place = if first == "~" && names.is_empty() {
            Place::Home
        } else if !slow && !writable(cwd) {
            Place::Locked
        } else {
            Place::Open
        };
        Folder { parts, place }
    }

    fn look(&self, path: &Path) -> Seen {
        let changed = std::fs::metadata(path).and_then(|m| m.modified()).ok();
        let lock = || self.seen.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(seen) = lock().get(path).filter(|s| s.changed == changed) {
            return seen.clone();
        }
        let mut folders = Vec::new();
        let mut anchor = false;
        let mut count = 0;
        for entry in std::fs::read_dir(path).into_iter().flatten().flatten() {
            count += 1;
            if count > MOST {
                break;
            }
            let name = entry.file_name();
            anchor |= name.to_str().is_some_and(|n| ANCHORS.contains(&n));
            // A link can be a folder too.
            if entry
                .file_type()
                .is_ok_and(|kind| kind.is_dir() || kind.is_symlink())
            {
                folders.push(name.to_string_lossy().into_owned());
            }
        }
        let seen = Seen {
            changed,
            folders: folders.into(),
            anchor,
            cut: count > MOST,
        };
        let mut known = lock();
        if known.len() >= 256 {
            known.clear();
        }
        known.insert(path.to_owned(), seen.clone());
        seen
    }
}

/// The shortest start of `name` that no other folder has.
fn shortest(name: &str, folders: &[String]) -> String {
    let least = if name.starts_with('.') { 2 } else { 1 };
    name.char_indices()
        .map(|(at, c)| at + c.len_utf8())
        .skip(least - 1)
        .map(|end| &name[..end])
        .find(|start| !folders.iter().any(|f| f != name && f.starts_with(start)))
        .unwrap_or(name)
        .to_owned()
}

fn writable(path: &Path) -> bool {
    let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
        return true;
    };
    // SAFETY: a C string that lives through the call.
    unsafe { libc::access(path.as_ptr(), libc::W_OK) == 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(folder: &Folder) -> String {
        let one = |p: &Part| match (&p.short, p.anchor) {
            (Some(short), _) => format!("{}({short})", p.name),
            (None, true) => format!("[{}]", p.name),
            (None, false) => p.name.clone(),
        };
        folder.parts.iter().map(one).collect::<Vec<_>>().join("/")
    }

    #[test]
    fn folders_lose_what_nobody_needs() {
        let home = std::env::temp_dir().join(format!("nosh-folders-{}", std::process::id()));
        for dir in [
            "Dev/nosh/crates/x",
            "Desktop",
            "olmeca/exploits/web",
            "olmeca/evidence",
            ".config/nosh",
            ".cache",
        ] {
            std::fs::create_dir_all(home.join(dir)).unwrap();
        }
        std::fs::write(home.join("Dev/nosh/Cargo.toml"), "").unwrap();
        std::fs::write(home.join("Device"), "").unwrap();
        let folders = Folders::default();
        let disk = Disk::default();
        let look = |path: &str, whole: &[&Path]| {
            shown(&folders.folder(&home.join(path), &home, whole, &disk))
        };
        assert_eq!(look("", &[]), "[~]");
        assert_eq!(
            look("Dev/nosh/crates/x", &[]),
            "[~]/Dev(Dev)/[nosh]/crates(c)/[x]".replace("Dev(Dev)", "Dev")
        );
        assert_eq!(
            look("olmeca/exploits/web", &[]),
            "[~]/olmeca(o)/exploits(ex)/[web]"
        );
        assert_eq!(
            look("olmeca/exploits/web", &[&home.join("olmeca")]),
            "[~]/[olmeca]/exploits(ex)/[web]"
        );
        assert_eq!(look(".config/nosh", &[]), "[~]/.config(.co)/[nosh]");

        // A folder that appears is noticed.
        std::fs::create_dir(home.join("olmeca/exports")).unwrap();
        assert_eq!(
            look("olmeca/exploits/web", &[]),
            "[~]/olmeca(o)/exploits(expl)/[web]"
        );
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn from_the_root_of_the_disk() {
        let (folders, disk) = (Folders::default(), Disk::default());
        let home = Path::new("/home/x");
        let look = |path: &str| folders.folder(Path::new(path), home, &[], &disk);
        assert_eq!(shown(&look("/")), "[]/");
        assert_eq!(shown(&look("/usr")), "[]/[usr]");
        assert_eq!(look("/home/x").place, Place::Home);
        // As root in a container, home is /root; a home of `/` is no home.
        let root = folders.folder(Path::new("/etc"), Path::new("/"), &[], &disk);
        assert_eq!(shown(&root), "[]/[etc]");
    }
}
