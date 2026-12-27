//! Files and folders of all the machine, from the index, and what is near:
//! the folder of the shell as it is now, and the folders one goes to.

use crate::index::{Ask, Index, Kept, Plan, Taste, build, search, skip};
use crate::query::Query;
use crate::source::{Answer, Item, Show, Source};
use crate::visits::Visit;
use std::collections::HashSet;
use std::ffi::OsString;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

/// How many are found of each search: nobody goes further down.
const LIMIT: usize = 2000;
/// How many of the first ones are looked at, to leave out what is gone.
const CHECKED: usize = 100;

pub struct Files {
    kept: Kept,
    /// Which file the index in use is, and the index.
    index: Mutex<Option<(u64, Arc<Known>)>>,
    /// The folder of the shell, as it is now.
    near: Mutex<Option<Arc<Known>>>,
    /// Only folders, and first the ones visited.
    folders: bool,
    visits: Vec<Visit>,
    home: PathBuf,
    cwd: PathBuf,
}

struct Known {
    index: Index,
    taste: Taste,
}

/// The number of the file of an index: another one is another index.
fn number(path: &Path) -> Option<u64> {
    std::fs::metadata(path).ok().map(|m| m.ino())
}

impl Files {
    pub fn new(kept: Kept, home: &Path, cwd: &Path, visits: Option<Vec<Visit>>) -> Self {
        Self {
            kept,
            index: Mutex::default(),
            near: Mutex::default(),
            folders: visits.is_some(),
            visits: visits.unwrap_or_default(),
            home: home.to_owned(),
            cwd: cwd.to_owned(),
        }
    }

    fn known(&self, index: Index) -> Arc<Known> {
        Arc::new(Known {
            taste: Taste::new(&index, &self.home, &self.cwd),
            index,
        })
    }

    /// Looks at the folder of the shell, not very deep.
    pub fn look_near(&self) {
        let plan = Plan {
            roots: vec![self.cwd.clone()],
            skip: skip::Skip::new(&self.home, &[]).mounts(),
            settings: 0,
            threads: 1,
            limit: 300,
        };
        let known = self.known(Index::of(build(&plan, None).0));
        *self.near.lock().unwrap_or_else(PoisonError::into_inner) = Some(known);
    }

    /// Takes the index there is; whether it is another than the one it had.
    pub fn renew(&self) -> bool {
        let Some(number) = number(&self.kept.path) else {
            return false;
        };
        let had = self
            .index
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|i| i.0);
        if had == Some(number) {
            return false;
        }
        let Ok(index) = self.kept.open() else {
            return false;
        };
        let known = self.known(index);
        *self.index.lock().unwrap_or_else(PoisonError::into_inner) = Some((number, known));
        true
    }

    /// Everything that has what was typed, the best first; all of it with no
    /// limit.
    pub fn find(
        &self,
        query: &Query,
        limit: usize,
        stop: &(dyn Fn() -> bool + Sync),
    ) -> Option<Found> {
        let far = self
            .index
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .map(|i| i.1.clone());
        let near = self
            .near
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let mut found = Found::default();
        let mut ranked: Vec<(u64, PathBuf, bool)> = Vec::new();
        let mut seen: HashSet<PathBuf> = HashSet::new();
        for visit in self
            .visits
            .iter()
            .filter(|v| !query.is_empty() && self.fits(query, &v.path))
        {
            if seen.insert(visit.path.clone()) {
                found.paths.push((visit.path.clone(), true));
                found.total += 1;
            }
        }
        for (place, known) in [near, far].into_iter().flatten().enumerate() {
            let ask = Ask {
                query,
                home: &self.home,
                limit,
                folders: self.folders,
                stop,
            };
            let hits = search(&known.index, &known.taste, &ask)?;
            // What is near is in the index too, or will be.
            found.of = found.of.max(known.index.entries());
            let mut twice = 0;
            for key in &hits.keys {
                let (path, folder) = known.index.path_at((key & 0xffff_ffff) as usize);
                let path = PathBuf::from(OsString::from_vec(path));
                if seen.contains(&path) {
                    twice += 1;
                    continue;
                }
                if place == 0 {
                    seen.insert(path.clone());
                }
                ranked.push((*key, path, folder));
            }
            found.total += hits.total - twice;
        }
        ranked.sort_unstable_by_key(|r| r.0 >> 32);
        found.paths.extend(
            ranked
                .into_iter()
                .take(limit)
                .map(|(_, path, folder)| (path, folder)),
        );
        let before = found.paths.len();
        let mut at = 0;
        found.paths.retain(|(path, _)| {
            at += 1;
            at > CHECKED || path.symlink_metadata().is_ok()
        });
        found.total -= (before - found.paths.len()).min(found.total);
        Some(found)
    }

    /// Whether every word typed is somewhere in the path of a folder.
    fn fits(&self, query: &Query, path: &Path) -> bool {
        crate::index::search::fits(query, &self.home, path.as_os_str().as_bytes())
    }

    /// Before anything is typed: the folders visited, or what is in this
    /// folder, the newest first.
    fn start(&self) -> Found {
        let mut found = Found::default();
        if self.folders {
            found.paths = self
                .visits
                .iter()
                .filter(|v| v.path != self.cwd)
                .filter(|v| v.path.is_dir())
                .map(|v| (v.path.clone(), true))
                .collect();
        }
        let near = self
            .near
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(near) = near {
            let index = &near.index;
            // By how deep it is, hidden ones after the others, the newest first.
            let mut all: Vec<(usize, bool, i64, PathBuf, bool)> = Vec::new();
            let mut depth = vec![0usize; index.folders().len()];
            for (at, folder) in index.folders().iter().enumerate() {
                if let Some(above) = depth.get(folder.parent as usize) {
                    depth[at] = above + 1;
                }
                let parent = PathBuf::from(OsString::from_vec(index.folder_path(at)));
                let text = &index.names()[index.block(at)];
                let mut start = 0;
                for end in memchr::memchr2_iter(0, b'/', text) {
                    let name = &text[start..end];
                    start = end + 1;
                    let folder = text[end] == b'/';
                    if (self.folders && !folder) || all.len() >= LIMIT * 2 {
                        continue;
                    }
                    let path = parent.join(std::ffi::OsStr::from_bytes(name));
                    let date = path.symlink_metadata().map_or(0, |m| m.mtime());
                    all.push((depth[at], name.starts_with(b"."), -date, path, folder));
                }
            }
            all.sort_unstable();
            let seen: HashSet<PathBuf> = found.paths.iter().map(|p| p.0.clone()).collect();
            let all = all.into_iter().filter(|a| !seen.contains(&a.3));
            found.paths.extend(all.map(|a| (a.3, a.4)));
        }
        found.total = found.paths.len();
        let far = self.index.lock().unwrap_or_else(PoisonError::into_inner);
        found.of = far.as_ref().map_or(found.total, |i| i.1.index.entries());
        found
    }
}

#[derive(Default)]
pub struct Found {
    /// Each one, and whether it is a folder.
    pub paths: Vec<(PathBuf, bool)>,
    pub total: usize,
    pub of: usize,
}

impl Source for Files {
    fn search(
        &self,
        typed: &str,
        _last: Option<&Arc<dyn Answer>>,
        stop: &(dyn Fn() -> bool + Sync),
    ) -> Option<Arc<dyn Answer>> {
        let query = Query::parse(typed);
        let found = if query.is_empty() {
            self.start()
        } else {
            self.find(&query, LIMIT, stop)?
        };
        Some(Arc::new(Paths {
            query,
            found,
            home: self.home.clone(),
            cwd: self.cwd.clone(),
        }))
    }

    fn busy(&self) -> bool {
        self.index
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_none()
    }
}

struct Paths {
    query: Query,
    found: Found,
    home: PathBuf,
    cwd: PathBuf,
}

/// A path as one would write it here: from this folder if it is inside of
/// it, or from the home.
pub fn written(path: &Path, home: &Path, cwd: &Path) -> (String, PathBuf) {
    let short = path
        .strip_prefix(cwd)
        .ok()
        .filter(|p| !p.as_os_str().is_empty());
    if let Some(rest) = short.filter(|_| cwd != Path::new("/")) {
        return (rest.to_string_lossy().into_owned(), rest.to_owned());
    }
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => ("~".to_owned(), path.to_owned()),
        Ok(rest) => (format!("~/{}", rest.to_string_lossy()), path.to_owned()),
        Err(_) => (path.to_string_lossy().into_owned(), path.to_owned()),
    }
}

/// Where the name starts in a path, in characters.
pub fn name_of(text: &str) -> usize {
    let body = text.strip_suffix('/').unwrap_or(text);
    body.rfind('/').map_or(0, |at| body[..=at].chars().count())
}

impl Answer for Paths {
    fn total(&self) -> usize {
        self.found.total
    }

    fn of(&self) -> usize {
        self.found.of
    }

    fn item(&self, rank: usize) -> Option<Item> {
        let (path, folder) = self.found.paths.get(rank)?;
        let (mut text, value) = written(path, &self.home, &self.cwd);
        if *folder && !text.ends_with('/') {
            text.push('/');
        }
        Some(Item {
            name: name_of(&text),
            text,
            value: value.into_os_string().into_vec(),
            show: Show::Path(path.clone()),
            ..Item::default()
        })
    }

    fn marks(&self, item: &Item) -> Vec<usize> {
        crate::index::search::marks(&self.query, &self.home, &item.text)
    }
}
