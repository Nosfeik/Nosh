//! What git would say of a repository, read by nosh itself.
//!
//! Looking stops after [`LIMIT`], and what was counted until then is said as
//! what it is: at least so many.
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

/// After this long, what was counted is all that is said.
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
/// From a question on, how long nobody is told of anything. The shell still
/// has in its hands the answer it was waiting for, and takes what comes right
/// behind it for something of the prompt before. And so, several pieces are
/// one change on the screen, not one after another.
pub(crate) const SETTLE: Duration = Duration::from_millis(12);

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

impl Place {
    /// Without files of its own: only what git keeps.
    pub fn bare(&self) -> bool {
        self.work == self.git
    }

    /// The name of a second working folder of a repository, `x` in
    /// `.git/worktrees/x`.
    fn worktree(&self) -> Option<String> {
        let all = self.git.parent()?.file_name()?;
        let name = self.git.file_name()?.to_str()?;
        (all == "worktrees").then(|| name.to_owned())
    }

    /// Where the branches and the stashes are: with a second working folder,
    /// in the first one.
    fn common(&self) -> PathBuf {
        match small_file(&self.git.join("commondir")) {
            Some(path) => self.git.join(path.trim()),
            None => self.git.clone(),
        }
    }
}

/// What there is to say of a repository besides its branch and its files.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct More {
    pub stashes: usize,
    /// A tag of this very commit.
    pub tag: Option<String>,
    /// Which step of a rebase it is in, and of how many.
    pub step: Option<(usize, usize)>,
    /// The distance to where it is pushed, when that is not the branch it
    /// follows.
    pub push_behind: usize,
    pub push_ahead: usize,
    /// Submodules at another commit. They are among the changed files too.
    pub submodules: usize,
    pub bare: bool,
    pub worktree: Option<String>,
    /// There was no time to look at everything: there may be more of each.
    pub partial: bool,
}

/// Whether a folder is a repository without a working folder. The `.git` of
/// another one is not: there, one is in that one.
fn bare(folder: &Path) -> bool {
    let has = |name: &str| folder.join(name);
    folder.file_name().is_some_and(|name| name != ".git")
        && has("HEAD").is_file()
        && has("objects").is_dir()
        && has("refs").is_dir()
}

/// The repository a folder is in. `home` is not one, even if it has a `.git`:
/// that is how some keep their settings.
pub fn find(folder: &Path, home: &Path, disk: &Disk) -> Option<Place> {
    if disk.slow(folder) {
        return None;
    }
    let work = folder
        .ancestors()
        .find(|f| f.join(".git").exists() || bare(f))?;
    if work == home {
        return None;
    }
    if !work.join(".git").exists() {
        return Some(Place {
            work: work.to_owned(),
            git: work.to_owned(),
        });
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
        // The branches are in tables, and the good one is not said here.
        if name == "refs/heads/.invalid" {
            return None;
        }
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

/// Which step it is in, of how many, when what is half done has steps.
fn step(place: &Place) -> Option<(usize, usize)> {
    let number = |file: &str| {
        let text = small_file(&place.git.join(file))?;
        text.trim().parse::<usize>().ok()
    };
    [
        ("rebase-merge/msgnum", "rebase-merge/end"),
        ("rebase-apply/next", "rebase-apply/last"),
    ]
    .into_iter()
    .find_map(|(now, all)| Some((number(now)?, number(all)?)))
}

/// Each stash is a line of what is written of them.
fn stashes(place: &Place) -> usize {
    use std::io::Read;
    let path = place.common().join("logs/refs/stash");
    if !std::fs::metadata(&path).is_ok_and(|m| m.is_file()) {
        return 0;
    }
    let mut text = Vec::new();
    let Ok(file) = std::fs::File::open(path) else {
        return 0;
    };
    let _ = file.take(1 << 20).read_to_end(&mut text);
    text.iter().filter(|byte| **byte == b'\n').count()
}

/// The tag of a commit. With several, the last one by its numbers.
fn tag(repository: &gix::Repository, stop: &AtomicBool) -> Option<String> {
    let head = repository.head_id().ok()?.detach();
    let start = Instant::now();
    let references = repository.references().ok()?;
    let all = references.tags().ok()?.peeled().ok()?;
    let mut found: Vec<String> = Vec::new();
    for (turn, tag) in all.enumerate() {
        let long = turn % 256 == 0 && start.elapsed() > TAGS;
        if long || stop.load(Ordering::Relaxed) {
            break;
        }
        let Ok(tag) = tag else { continue };
        if tag.try_id().is_some_and(|id| id.detach() == head) {
            found.push(tag.name().shorten().to_string());
        }
    }
    let numbers = |name: &str| {
        let parts = name.split(|c: char| !c.is_ascii_digit());
        parts
            .filter_map(|p| p.parse::<u64>().ok())
            .collect::<Vec<_>>()
    };
    found.into_iter().max_by_key(|name| numbers(name))
}

/// The most that looking for a tag can take.
const TAGS: Duration = Duration::from_millis(300);

/// The distance to the branch of the remote where this one is pushed, when it
/// is another one than where it comes from.
fn push_distance(repository: &gix::Repository) -> Option<(usize, usize)> {
    let name = repository.head_name().ok()??;
    let short = name.shorten().to_string();
    let settings = repository.config_snapshot();
    let of = |key: &str| Some(settings.string(key)?.to_string());
    let remote = of(&format!("branch.{short}.pushRemote")).or_else(|| of("remote.pushDefault"))?;
    if of(&format!("branch.{short}.remote")).as_ref() == Some(&remote) {
        return None;
    }
    let there = format!("refs/remotes/{remote}/{short}");
    distance_to(repository, there.as_str())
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
    if !place.bare() {
        // `core.worktree` can point to the whole disk.
        let real = |path: &Path| std::fs::canonicalize(path).ok();
        if real(repository.workdir()?)? != real(&place.work)? {
            return None;
        }
    }
    drop_programs(&mut repository)?;
    repository.object_cache_size_if_unset(4 << 20);
    let mut changes = Changes {
        action: action(place),
        more: More {
            stashes: stashes(place),
            step: step(place),
            bare: place.bare(),
            worktree: place.worktree(),
            ..More::default()
        },
        ..Changes::default()
    };
    if let Some((ahead, behind)) = distance(&repository) {
        (changes.ahead, changes.behind) = (ahead, behind);
    }
    if let Some((ahead, behind)) = push_distance(&repository) {
        (changes.more.push_ahead, changes.more.push_behind) = (ahead, behind);
    }
    changes.more.tag = tag(&repository, stop);
    if place.bare() {
        return Some(changes);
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
        let item = match item {
            Ok(item) => item,
            Err(_) if stop.load(Ordering::Relaxed) => break,
            Err(_) => return None,
        };
        match item {
            gix::status::Item::TreeIndex(_) => changes.staged += 1,
            gix::status::Item::IndexWorktree(item) => {
                changes.more.submodules += usize::from(submodule(&item));
                match item.summary() {
                    Some(Summary::Added) => changes.untracked += 1,
                    Some(Summary::Conflict) => changes.conflicts += 1,
                    Some(_) => changes.changed += 1,
                    None => {}
                }
            }
        }
    }
    // What was counted until then is true: there are at least so many.
    changes.more.partial = stop.load(Ordering::Relaxed);
    Some(changes)
}

fn submodule(item: &gix::status::index_worktree::Item) -> bool {
    use gix::status::plumbing::index_as_worktree::{Change, EntryStatus};
    let gix::status::index_worktree::Item::Modification { status, .. } = item else {
        return false;
    };
    matches!(
        status,
        EntryStatus::Change(Change::SubmoduleModification(_))
    )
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
    distance_to(repository, upstream.as_ref())
}

fn distance_to<'a>(
    repository: &gix::Repository,
    upstream: impl TryInto<
        &'a gix::refs::PartialNameRef,
        Error: std::error::Error + Send + Sync + 'static,
    >,
) -> Option<(usize, usize)> {
    let upstream = repository.find_reference(upstream).ok()?;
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
            // In a small repository it is known before the shell has read the
            // answer to its question.
            std::thread::sleep(SETTLE.saturating_sub(took));
            done();
            if big {
                nosh_core::sys::give_back_memory();
            }
            return;
        }
    }
}

/// [`look`] with somebody at the clock.
pub(crate) fn limited(place: &Place) -> Option<Changes> {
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
