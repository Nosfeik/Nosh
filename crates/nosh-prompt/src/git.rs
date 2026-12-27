//! What git would say of a repository, read by nosh itself.
//!
//! No `git` is ever run, for two reasons: nothing has to be started for a
//! prompt, and `git status` runs what the repository's own settings say
//! (`core.fsmonitor`, the `clean` of a filter). A pentester walks into
//! repositories that others made, some of them taken from a target. Here
//! those settings are dropped before looking, and nothing is ever written.

use crate::facts::{Changes, Git, Head};
use nosh_core::disk::Disk;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// After this long, a repository only says its branch.
const LIMIT: Duration = Duration::from_secs(2);
/// And it is not looked at again for this long.
const REST: Duration = Duration::from_secs(20);
/// What was known is shown as if it were current when the last look took less
/// than this, and corrected when it ends. A repository of eighty thousand
/// files takes 60 ms: in gray, it would blink at every command.
const QUICK: Duration = Duration::from_millis(150);
/// An index this big, never looked at, is taken for a slow one. Some hundred
/// thousand files.
const BIG_INDEX: u64 = 10 << 20;
/// Threads for the files of a repository.
const THREADS: usize = 4;
/// Repositories remembered at most.
const MOST: usize = 64;

/// Where a repository has its things.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Place {
    pub work: PathBuf,
    /// Its `.git`, or the folder that a `.git` file names.
    pub git: PathBuf,
}

/// The repository a folder is in. `home` is not one, even if it has a `.git`:
/// that is how some keep their settings.
pub fn find(folder: &Path, home: &Path, disk: &Disk) -> Option<Place> {
    if disk.slow(folder) {
        return None;
    }
    let work = folder.ancestors().find(|f| f.join(".git").exists())?;
    if work == home {
        return None;
    }
    let dot = work.join(".git");
    let git = if dot.is_dir() {
        dot
    } else {
        // A worktree or a submodule: `gitdir: ../.git/worktrees/x`.
        let text = small_file(&dot)?;
        work.join(text.strip_prefix("gitdir:")?.trim())
    };
    Some(Place {
        work: work.to_owned(),
        git,
    })
}

/// The branch, read from the only file that says it.
pub fn head(place: &Place) -> Option<Head> {
    let text = small_file(&place.git.join("HEAD"))?;
    let text = text.trim();
    if let Some(name) = text.strip_prefix("ref:") {
        let name = name.trim();
        return Some(Head::Branch(
            name.strip_prefix("refs/heads/").unwrap_or(name).to_owned(),
        ));
    }
    // Half way through a rebase, the branch it will be.
    for file in ["rebase-merge/head-name", "rebase-apply/head-name"] {
        if let Some(name) = small_file(&place.git.join(file))
            && let Some(name) = name.trim().strip_prefix("refs/heads/")
        {
            return Some(Head::Branch(name.to_owned()));
        }
    }
    text.get(..8).map(|id| Head::Commit(id.to_owned()))
}

/// What the files of a state in progress say.
fn action(place: &Place) -> Option<&'static str> {
    [
        ("rebase-merge", "rebase"),
        ("rebase-apply/applying", "am"),
        ("rebase-apply", "rebase"),
        ("MERGE_HEAD", "merge"),
        ("CHERRY_PICK_HEAD", "cherry-pick"),
        ("REVERT_HEAD", "revert"),
        ("BISECT_LOG", "bisect"),
    ]
    .into_iter()
    .find(|(file, _)| place.git.join(file).exists())
    .map(|(_, name)| name)
}

/// A repository of others can have anything as its `HEAD`: a device, a
/// thousand megabytes.
fn small_file(path: &Path) -> Option<String> {
    use std::io::Read;
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut text = String::new();
    let file = std::fs::File::open(path).ok()?;
    file.take(4096).read_to_string(&mut text).ok()?;
    Some(text)
}

/// Looks at everything. `None` when it was told to stop, or when there is
/// something it does not understand.
pub fn look(place: &Place, stop: &Arc<AtomicBool>) -> Option<Changes> {
    let mut repository = gix::open_opts(&place.work, gix::open::Options::default()).ok()?;
    // `core.worktree` can point to the whole disk.
    let real = |path: &Path| std::fs::canonicalize(path).ok();
    if real(repository.workdir()?)? != real(&place.work)? {
        return None;
    }
    drop_programs(&mut repository)?;
    repository.object_cache_size_if_unset(4 << 20);
    let mut changes = Changes {
        action: action(place),
        ..Changes::default()
    };
    if let Some((ahead, behind)) = distance(&repository) {
        (changes.ahead, changes.behind) = (ahead, behind);
    }
    let status = repository
        .status(gix::progress::Discard)
        .ok()?
        .should_interrupt_owned(stop.clone())
        .index_worktree_rewrites(None)
        .tree_index_track_renames(gix::status::tree_index::TrackRenames::Disabled)
        // Only whether a submodule is at another commit: looking inside means
        // opening another repository with settings of its own.
        .index_worktree_submodules(gix::status::Submodule::Given {
            ignore: gix::submodule::config::Ignore::Dirty,
            check_dirty: true,
        })
        .index_worktree_options_mut(|options| options.thread_limit = Some(THREADS))
        .into_iter(None)
        .ok()?;
    for item in status {
        use gix::status::index_worktree::iter::Summary;
        match item.ok()? {
            gix::status::Item::TreeIndex(_) => changes.staged += 1,
            gix::status::Item::IndexWorktree(item) => match item.summary() {
                Some(Summary::Added) => changes.untracked += 1,
                Some(Summary::Conflict) => changes.conflicts += 1,
                Some(_) => changes.changed += 1,
                None => {}
            },
        }
    }
    (!stop.load(Ordering::Relaxed)).then_some(changes)
}

/// Takes out of the settings, only in memory, what could run something.
fn drop_programs(repository: &mut gix::Repository) -> Option<()> {
    let mut settings = repository.config_snapshot_mut();
    for name in ["filter", "diff", "merge", "alias"] {
        let sections: Vec<_> = settings
            .sections_and_ids_by_name(name)
            .into_iter()
            .flatten()
            .map(|(_, id)| id)
            .collect();
        for id in sections {
            settings.remove_section_by_id(id);
        }
    }
    settings.commit().ok().map(|_| ())
}

/// Commits of this branch and of the one it follows that the other has not.
fn distance(repository: &gix::Repository) -> Option<(usize, usize)> {
    let name = repository.head_name().ok()??;
    let upstream = repository
        .branch_remote_tracking_ref_name(name.as_ref(), gix::remote::Direction::Fetch)?
        .ok()?;
    let upstream = repository.find_reference(upstream.as_ref()).ok()?;
    let upstream = upstream.into_fully_peeled_id().ok()?.detach();
    let mine = repository.head_id().ok()?.detach();
    if mine == upstream {
        return Some((0, 0));
    }
    let found = repository.ahead_behind_counts(mine, upstream).ok()?;
    Some((found.ahead, found.behind))
}

#[derive(Default)]
struct Known {
    /// What the last look saw.
    changes: Option<Changes>,
    took: Option<Duration>,
    /// It took more than the limit.
    gave_up: Option<Instant>,
    looking: bool,
    /// Somebody asked while it was being looked at.
    again: bool,
}

/// The repositories the shells are in, each looked at by one thread at a time.
#[derive(Default)]
pub struct Repositories {
    known: Mutex<HashMap<PathBuf, Known>>,
}

impl Repositories {
    fn lock(&self) -> MutexGuard<'_, HashMap<PathBuf, Known>> {
        self.known.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What is known now: the branch is always the one of this moment.
    pub fn now(&self, place: &Place) -> Option<Git> {
        let head = head(place)?;
        let known = self.lock();
        let known = known.get(&place.git);
        let changes = known.and_then(|k| k.changes.clone());
        let looking = known.is_some_and(|k| k.looking);
        let quick = match known.and_then(|k| k.took) {
            Some(took) => took < QUICK,
            None => std::fs::metadata(place.git.join("index")).is_ok_and(|m| m.len() < BIG_INDEX),
        };
        Some(Git {
            head,
            stale: looking && !quick,
            changes: changes.unwrap_or_default(),
        })
    }

    /// Looks at the repository in another thread, and calls `done` when what
    /// is known of it has changed, or is no longer in doubt.
    pub fn refresh(self: &Arc<Self>, place: &Place, done: impl Fn() + Send + 'static) {
        let mut known = self.lock();
        if known.len() >= MOST && !known.contains_key(&place.git) {
            known.retain(|_, k| k.looking);
        }
        let entry = known.entry(place.git.clone()).or_default();
        if entry.looking {
            entry.again = true;
            return;
        }
        if entry.gave_up.is_some_and(|when| when.elapsed() < REST) {
            return;
        }
        entry.looking = true;
        drop(known);
        let (all, place) = (self.clone(), place.clone());
        let started = std::thread::Builder::new()
            .name("git".to_owned())
            .stack_size(1 << 20)
            .spawn({
                let place = place.clone();
                move || all.look_until_quiet(&place, &done)
            });
        if started.is_err() {
            self.lock().remove(&place.git);
        }
    }

    fn look_until_quiet(&self, place: &Place, done: &dyn Fn()) {
        loop {
            let start = Instant::now();
            let changes = limited(place);
            let took = start.elapsed();
            let big = {
                let mut known = self.lock();
                let entry = known.entry(place.git.clone()).or_default();
                entry.gave_up = (took >= LIMIT).then(Instant::now);
                entry.took = Some(took);
                entry.changes = changes;
                entry.looking = std::mem::take(&mut entry.again);
                if entry.looking {
                    continue;
                }
                took >= QUICK
            };
            done();
            if big {
                nosh_core::sys::give_back_memory();
            }
            return;
        }
    }
}

/// [`look`] with somebody at the clock.
fn limited(place: &Place) -> Option<Changes> {
    let stop = Arc::new(AtomicBool::new(false));
    let finished = Arc::new((Mutex::new(false), std::sync::Condvar::new()));
    let watch = std::thread::Builder::new()
        .name("git-limit".to_owned())
        .stack_size(64 * 1024)
        .spawn({
            let (stop, finished) = (stop.clone(), finished.clone());
            move || {
                let guard = finished.0.lock().unwrap_or_else(PoisonError::into_inner);
                let _ = finished
                    .1
                    .wait_timeout_while(guard, LIMIT, |finished| !*finished)
                    .map(|(guard, _)| {
                        if !*guard {
                            stop.store(true, Ordering::Relaxed);
                        }
                    });
            }
        });
    // What others wrote can be broken in ways nobody thought of.
    let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| look(place, &stop)));
    *finished.0.lock().unwrap_or_else(PoisonError::into_inner) = true;
    finished.1.notify_all();
    if let Ok(watch) = watch {
        let _ = watch.join();
    }
    found.ok().flatten()
}
