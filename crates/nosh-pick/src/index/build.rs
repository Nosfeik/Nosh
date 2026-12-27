//! Walks the disk and makes the index, or brings up to date the one there is.
//!
//! Only names are read. A folder whose date has not changed is not read again:
//! its names are taken from the last index, and only the date of the folders
//! inside of it has to be asked for.

use super::format::{Folder, Index, NO_PARENT, Tree};
use super::skip::Skip;
use crate::list::in_threads;
use std::collections::HashMap;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

pub struct Plan {
    pub roots: Vec<PathBuf>,
    pub skip: Skip,
    /// What the roots and exclusions come to in a number.
    pub settings: u64,
    pub threads: usize,
    /// Stops after so many folders; 0 for no limit.
    pub limit: usize,
}

/// What a walk did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Work {
    pub folders: usize,
    /// How many had to be read; the others were as the last time.
    pub read: usize,
}

/// A folder that was looked at.
struct Seen {
    parent: usize,
    /// Its place among those of its parent, which gives the order.
    order: usize,
    date: i64,
    names: Vec<u8>,
    count: u32,
    /// Where its name is in the names of its parent.
    name: u32,
}

struct Job {
    path: PathBuf,
    parent: usize,
    order: usize,
    name: u32,
    /// Which one it was in the last index.
    old: Option<usize>,
}

#[derive(Default)]
struct Queue {
    jobs: Vec<Job>,
    /// How many are being looked at, which can bring more.
    busy: usize,
}

struct Walk<'a> {
    plan: &'a Plan,
    last: Option<&'a Index>,
    /// In the last index, the first folder inside of each one and the next
    /// one beside it.
    inside: Vec<u32>,
    beside: Vec<u32>,
    now: i64,
    queue: Mutex<Queue>,
    more: Condvar,
    next: AtomicUsize,
    read: AtomicUsize,
}

const NOBODY: usize = usize::MAX;
/// The date of a folder that has to be read again whatever it says.
const UNSURE: i64 = i64::MIN;

pub fn build(plan: &Plan, last: Option<&Index>) -> (Tree, Work) {
    let last = last.filter(|l| l.settings() == plan.settings);
    let (inside, beside) = last.map(children).unwrap_or_default();
    let mut roots = Vec::new();
    let mut jobs = Vec::new();
    for (order, root) in plan.roots.iter().enumerate() {
        // One inside of another would be twice.
        let twice = plan.roots.iter().enumerate();
        if twice
            .clone()
            .any(|(at, r)| (root.starts_with(r) && root != r) || (at < order && r == root))
        {
            continue;
        }
        jobs.push(Job {
            path: root.clone(),
            parent: NOBODY,
            order,
            name: u32::try_from(roots.len()).unwrap_or(0),
            old: last.and_then(|l| {
                let folders = l.folders().iter().enumerate();
                let mut tops = folders.filter(|(_, f)| f.parent == NO_PARENT);
                tops.find(|(at, _)| l.name(*at) == root.as_os_str().as_bytes())
                    .map(|(at, _)| at)
            }),
        });
        roots.extend_from_slice(root.as_os_str().as_bytes());
        roots.push(0);
    }
    let walk = Walk {
        plan,
        last,
        inside,
        beside,
        now: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_nanos()).unwrap_or(0)),
        queue: Mutex::new(Queue { jobs, busy: 0 }),
        more: Condvar::new(),
        next: AtomicUsize::new(0),
        read: AtomicUsize::new(0),
    };
    let mut seen = if plan.threads <= 1 {
        walk.work()
    } else {
        let turn = AtomicUsize::new(0);
        in_threads(plan.threads, || {
            // `in_threads` may start more than were asked for.
            if turn.fetch_add(1, Ordering::Relaxed) < plan.threads {
                walk.work()
            } else {
                Vec::new()
            }
        })
    };
    seen.sort_unstable_by_key(|s| s.0);
    let work = Work {
        folders: seen.len(),
        read: walk.read.load(Ordering::Relaxed),
    };
    (lay_out(seen, roots, plan.settings), work)
}

fn children(index: &Index) -> (Vec<u32>, Vec<u32>) {
    let folders = index.folders();
    let mut inside = vec![NO_PARENT; folders.len()];
    let mut beside = vec![NO_PARENT; folders.len()];
    for (at, folder) in folders.iter().enumerate().rev() {
        if folder.parent != NO_PARENT {
            let parent = folder.parent as usize;
            beside[at] = inside[parent];
            inside[parent] = u32::try_from(at).unwrap_or(NO_PARENT);
        }
    }
    (inside, beside)
}

impl Walk<'_> {
    fn work(&self) -> Vec<(usize, Seen)> {
        let mut mine = Vec::new();
        let mut found = Vec::new();
        let mut queue = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
        loop {
            let full = self.plan.limit > 0 && self.next.load(Ordering::Relaxed) >= self.plan.limit;
            if full {
                queue.jobs.clear();
            }
            // Only a look around: what is closer goes first.
            let next = if self.plan.limit > 0 && !queue.jobs.is_empty() {
                Some(queue.jobs.remove(0))
            } else {
                queue.jobs.pop()
            };
            let Some(job) = next else {
                if queue.busy == 0 {
                    self.more.notify_all();
                    return mine;
                }
                queue = self
                    .more
                    .wait(queue)
                    .unwrap_or_else(PoisonError::into_inner);
                continue;
            };
            queue.busy += 1;
            drop(queue);
            let number = self.next.fetch_add(1, Ordering::Relaxed);
            mine.extend(
                self.look(job, number, &mut found)
                    .map(|seen| (number, seen)),
            );
            queue = self.queue.lock().unwrap_or_else(PoisonError::into_inner);
            queue.busy -= 1;
            queue.jobs.append(&mut found);
            if queue.jobs.len() > 1 || queue.busy == 0 {
                self.more.notify_all();
            }
        }
    }

    fn look(&self, job: Job, number: usize, found: &mut Vec<Job>) -> Option<Seen> {
        let meta = std::fs::symlink_metadata(&job.path).ok();
        // A root can be a link.
        let meta = match meta {
            Some(m) if m.is_symlink() && job.parent == NOBODY => std::fs::metadata(&job.path).ok(),
            other => other,
        }?;
        if !meta.is_dir() {
            return None;
        }
        let date = meta
            .mtime()
            .saturating_mul(1_000_000_000)
            .saturating_add(meta.mtime_nsec());
        let same = self
            .last
            .zip(job.old)
            .filter(|(last, old)| last.dates()[*old] == date);
        let mut names = Vec::new();
        let mut count = 0;
        match same {
            Some((last, old)) => {
                names.extend_from_slice(&last.names()[last.block(old)]);
                count = last.folders()[old].count;
            }
            None => {
                self.read.fetch_add(1, Ordering::Relaxed);
                // One that cannot be read stays, empty.
                for entry in std::fs::read_dir(&job.path).into_iter().flatten().flatten() {
                    names.extend_from_slice(entry.file_name().as_bytes());
                    let folder = entry.file_type().is_ok_and(|t| t.is_dir());
                    names.push(if folder { b'/' } else { 0 });
                    count += 1;
                }
            }
        }
        // A cache that says so of itself: what it has does not matter.
        if has(&names, b"CACHEDIR.TAG") {
            names.clear();
            count = 0;
        }
        self.enter(&job, number, &names, found);
        Some(Seen {
            parent: job.parent,
            order: job.order,
            // Changed a moment ago: it could change again without its date
            // showing it.
            date: if self.now.saturating_sub(date) > 2_000_000_000 {
                date
            } else {
                UNSURE
            },
            names,
            count,
            name: job.name,
        })
    }

    /// The folders inside of one that have to be looked at.
    fn enter(&self, job: &Job, number: usize, names: &[u8], found: &mut Vec<Job>) {
        let mut known: HashMap<&[u8], usize> = HashMap::new();
        if let (Some(last), Some(old)) = (self.last, job.old) {
            let mut at = self.inside[old];
            while at != NO_PARENT {
                known.insert(last.name(at as usize), at as usize);
                at = self.beside[at as usize];
            }
        }
        let mut start = 0;
        for end in memchr::memchr2_iter(0, b'/', names) {
            let name = &names[start..end];
            let at = start;
            start = end + 1;
            if names[end] == 0 {
                continue;
            }
            let path = job.path.join(OsStr::from_bytes(name));
            if self.plan.skip.inside(&path, |beside| has(names, beside)) {
                continue;
            }
            found.push(Job {
                path,
                parent: number,
                order: at,
                name: u32::try_from(at).unwrap_or(u32::MAX),
                old: known.get(name).copied(),
            });
        }
    }
}

/// Whether a file is among the names of a folder.
fn has(names: &[u8], name: &[u8]) -> bool {
    memchr::memmem::find_iter(names, name).any(|at| {
        (at == 0 || matches!(names[at - 1], 0 | b'/')) && names.get(at + name.len()) == Some(&0)
    })
}

/// Puts the folders in order, each one followed by what is inside of it.
fn lay_out(seen: Vec<(usize, Seen)>, roots: Vec<u8>, settings: u64) -> Tree {
    let place: HashMap<usize, usize> = seen.iter().enumerate().map(|(at, s)| (s.0, at)).collect();
    let mut inside: Vec<Vec<usize>> = vec![Vec::new(); seen.len()];
    let mut next = Vec::new();
    for (at, (_, folder)) in seen.iter().enumerate() {
        match place.get(&folder.parent) {
            Some(parent) => inside[*parent].push(at),
            None => next.push(at),
        }
    }
    let by_order = |list: &mut Vec<usize>| {
        list.sort_unstable_by_key(|at| std::cmp::Reverse(seen[*at].1.order));
    };
    by_order(&mut next);
    inside.iter_mut().for_each(by_order);

    let total = seen.iter().map(|s| s.1.names.len()).sum();
    let mut tree = Tree {
        settings,
        folders: Vec::with_capacity(seen.len()),
        dates: Vec::with_capacity(seen.len()),
        roots,
        names: Vec::with_capacity(total),
    };
    let mut number = vec![NO_PARENT; seen.len()];
    while let Some(at) = next.pop() {
        let folder = &seen[at].1;
        let start = tree.names.len();
        // The places are numbers of 32 bits: more than that does not fit.
        let Ok(end) = u32::try_from(start + folder.names.len()) else {
            break;
        };
        let parent = place.get(&folder.parent).map_or(NO_PARENT, |p| number[*p]);
        let name = match parent {
            NO_PARENT => folder.name,
            parent => tree.folders[parent as usize].start + folder.name,
        };
        number[at] = u32::try_from(tree.folders.len()).unwrap_or(NO_PARENT);
        tree.folders.push(Folder {
            parent,
            name,
            start: end - u32::try_from(folder.names.len()).unwrap_or(0),
            count: folder.count,
        });
        tree.dates.push(folder.date);
        tree.names.extend_from_slice(&folder.names);
        next.append(&mut inside[at]);
    }
    tree
}

/// This process at the back of the line, for the processor and for the disk.
pub fn be_nice() {
    // Not tied to the terminal of whoever started it: a Ctrl+C is not for it.
    nosh_core::sys::detach();
    // SAFETY: neither call has pointers; not being able to is not a problem.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 15);
        // The idle class of the disk: class 3, shifted by 13.
        libc::syscall(libc::SYS_ioprio_set, 1, 0, 3 << 13);
    }
}

/// A number for some settings, to know when they are others.
fn fingerprint(parts: &[String]) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in parts.iter().flat_map(|p| p.bytes().chain([0])) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// What the settings of an index come to.
pub fn number(home: &Path, roots: &[String], skip: &[String]) -> u64 {
    let mut parts: Vec<String> = vec![home.to_string_lossy().into_owned()];
    parts.extend_from_slice(roots);
    parts.push(String::new());
    parts.extend_from_slice(skip);
    // Another version of nosh can leave out other things.
    parts.extend(super::skip::usual().map(str::to_owned));
    fingerprint(&parts)
}

pub fn plan(home: &Path, roots: &[String], skip: &[String], threads: usize) -> Plan {
    Plan {
        roots: roots
            .iter()
            .map(|r| super::skip::expand(home, r))
            .filter(|r| r.is_absolute())
            .collect(),
        skip: Skip::new(home, skip).mounts(),
        settings: number(home, roots, skip),
        threads,
        limit: 0,
    }
}
