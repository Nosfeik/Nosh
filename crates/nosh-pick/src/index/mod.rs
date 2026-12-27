//! The index of files: where they are by a piece of their name.
//!
//! A file in the cache folder, that whoever looks for something maps and
//! reads by itself; the daemon only keeps it up to date, and does it in
//! another process, at the back of the line.

pub mod build;
pub mod format;
pub mod search;
pub mod skip;
#[cfg(test)]
mod tests;

pub use build::{Plan, Work, build};
pub use format::{Index, place};
pub use search::{Ask, Taste, search};

use crate::disk;
use nosh_config::section::Pick;
use nosh_core::sys;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// The index of this machine and this user.
pub struct Kept {
    pub path: PathBuf,
    home: PathBuf,
    roots: Vec<String>,
    skip: Vec<String>,
}

impl Kept {
    pub fn new(home: &Path, settings: &Pick) -> Self {
        Self {
            path: place(&disk::cache(home)),
            home: home.to_owned(),
            roots: settings.locate_roots.clone(),
            skip: settings.locate_skip.clone(),
        }
    }

    /// `locate-roots = []` is for who does not want an index.
    pub fn wanted(&self) -> bool {
        !self.roots.is_empty()
    }

    /// The same settings, for another process.
    pub fn variables(&self) -> [(&'static str, String); 3] {
        [
            ("HOME", self.home.to_string_lossy().into_owned()),
            ("NOSH_LOCATE_ROOTS", self.roots.join(":")),
            ("NOSH_LOCATE_SKIP", self.skip.join(":")),
        ]
    }

    pub fn open(&self) -> io::Result<Index> {
        Index::open(&self.path)
    }

    /// How long ago it was looked at whether it was up to date. `None` if
    /// there is no index.
    pub fn age(&self) -> Option<Duration> {
        let date = std::fs::metadata(&self.path).ok()?.modified().ok()?;
        Some(SystemTime::now().duration_since(date).unwrap_or_default())
    }

    /// Whether it has to be looked at again: it is that old, or it was made
    /// with other settings.
    pub fn old(&self, limit: Duration) -> bool {
        let number = build::number(&self.home, &self.roots, &self.skip);
        self.age().is_none_or(|age| age > limit)
            || self.open().map_or(true, |index| index.settings() != number)
    }

    /// Takes away what one that was killed left half written.
    fn sweep(&self, dir: &Path) {
        let name = self.path.file_stem().unwrap_or_default().to_string_lossy();
        for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let file = entry.file_name().to_string_lossy().into_owned();
            let rest = file
                .strip_prefix(&*name)
                .and_then(|r| r.strip_suffix(".new"));
            let number = rest.and_then(|r| r.strip_prefix('.'));
            if number.is_some_and(|n| n.bytes().all(|b| b.is_ascii_digit())) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    /// Makes it, or brings it up to date. `None` when somebody else is at it.
    pub fn refresh(&self, threads: usize) -> io::Result<Option<Work>> {
        let dir = self.path.parent().unwrap_or(Path::new("/"));
        disk::private_dir(dir)?;
        let lock = std::fs::File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.path.with_extension("lock"))?;
        if !sys::try_lock(&lock)? {
            return Ok(None);
        }
        self.sweep(dir);
        let last = self.open().ok();
        let plan = build::plan(&self.home, &self.roots, &self.skip, threads);
        let (tree, work) = build(&plan, last.as_ref());
        let same = last.is_some_and(|last| {
            last.settings() == tree.settings
                && last.folders() == tree.folders
                && last.dates() == tree.dates
                && last.names() == tree.names
        });
        if same {
            // Its date says when it was last looked at.
            std::fs::File::options()
                .write(true)
                .open(&self.path)?
                .set_modified(SystemTime::now())?;
        } else {
            tree.save(&self.path)?;
        }
        Ok(Some(work))
    }
}
