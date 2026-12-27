//! Whether a path exists, asked at every keystroke: cached for a moment, and
//! never waiting for a disk that may not answer.
//!
//! A path below a network mount (NFS, SMB, sshfs, autofs...) is asked in a
//! thread of its own. The caller gets [`Kind::Unknown`] at once and can wait
//! for the answer later, out of the way, with [`Disk::settle`].

use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

const TRUST: Duration = Duration::from_millis(700);
const MOUNTS_TRUST: Duration = Duration::from_secs(5);
/// Paths kept at most; beyond it the cache starts over.
const MOST: usize = 4096;
/// Threads that may be waiting for slow disks at the same time.
const MOST_SLOW: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Dir,
    File,
    Missing,
    /// A folder on the way does not let this user look inside: it may be
    /// there, as `/root/.ssh/id_rsa` after a `sudo`.
    Hidden,
    /// The disk has not answered yet.
    Unknown,
}

#[derive(Clone)]
struct Listing {
    changed: Option<SystemTime>,
    checked: Instant,
    names: Arc<[OsString]>,
}

#[derive(Default)]
struct State {
    kinds: HashMap<PathBuf, (Instant, Kind)>,
    listings: HashMap<PathBuf, Listing>,
    slow: Vec<PathBuf>,
    mounts: Vec<PathBuf>,
    mounts_read: Option<Instant>,
}

#[derive(Default)]
struct Inner {
    state: Mutex<State>,
    answered: Condvar,
}

#[derive(Default, Clone)]
pub struct Disk {
    inner: Arc<Inner>,
}

impl Disk {
    pub fn kind(&self, path: &Path) -> Kind {
        let mut state = self.lock();
        if let Some((when, kind)) = state.kinds.get(path)
            && when.elapsed() < TRUST
        {
            return *kind;
        }
        if !state.is_slow(path) {
            drop(state);
            let kind = ask(path);
            self.lock().remember(path, kind);
            return kind;
        }
        if state.slow.iter().any(|p| p == path) || state.slow.len() >= MOST_SLOW {
            return Kind::Unknown;
        }
        state.slow.push(path.to_owned());
        drop(state);
        let (disk, path) = (self.clone(), path.to_owned());
        let asked = path.clone();
        let started = std::thread::Builder::new()
            .name("slow-disk".to_owned())
            .stack_size(64 * 1024)
            .spawn(move || {
                let kind = ask(&path);
                let mut state = disk.lock();
                state.slow.retain(|p| *p != path);
                state.remember(&path, kind);
                drop(state);
                disk.inner.answered.notify_all();
            });
        if started.is_err() {
            self.lock().slow.retain(|p| *p != asked);
        }
        Kind::Unknown
    }

    /// Whether a path is on a disk that may take long to answer: what is not
    /// needed is better not asked there.
    pub fn slow(&self, path: &Path) -> bool {
        self.lock().is_slow(path)
    }

    /// Whether something in `dir` starts with `prefix`. Always `false` on a
    /// slow disk: it is a nicety, not worth a listing over the network.
    pub fn any_with_prefix(&self, dir: &Path, prefix: &std::ffi::OsStr) -> bool {
        use std::os::unix::ffi::OsStrExt;
        self.listing(dir).iter().any(|name| {
            name.as_bytes().starts_with(prefix.as_bytes())
                && (prefix.as_bytes().starts_with(b".") || !name.as_bytes().starts_with(b"."))
        })
    }

    /// The names in a folder; none on a slow disk.
    pub fn listing(&self, dir: &Path) -> Arc<[OsString]> {
        let mut state = self.lock();
        let known = state.listings.get(dir).cloned();
        if let Some(listing) = &known
            && listing.checked.elapsed() < TRUST
        {
            return listing.names.clone();
        }
        if state.is_slow(dir) {
            return Arc::from([]);
        }
        drop(state);
        let changed = std::fs::metadata(dir).and_then(|m| m.modified()).ok();
        let names = match known {
            Some(listing) if listing.changed == changed => listing.names,
            _ => std::fs::read_dir(dir).map_or_else(
                |_| Arc::from([]),
                |entries| entries.flatten().map(|e| e.file_name()).collect(),
            ),
        };
        let mut state = self.lock();
        if state.listings.len() >= 64 {
            state.listings.clear();
        }
        state.listings.insert(
            dir.to_owned(),
            Listing {
                changed,
                checked: Instant::now(),
                names: names.clone(),
            },
        );
        names
    }

    /// Waits until no slow disk owes an answer; `false` when time ran out.
    pub fn settle(&self, most: Duration) -> bool {
        let state = self.lock();
        let (state, _) = self
            .inner
            .answered
            .wait_timeout_while(state, most, |s| !s.slow.is_empty())
            .unwrap_or_else(PoisonError::into_inner);
        state.slow.is_empty()
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.inner
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl State {
    fn remember(&mut self, path: &Path, kind: Kind) {
        if self.kinds.len() >= MOST {
            self.kinds.clear();
        }
        self.kinds.insert(path.to_owned(), (Instant::now(), kind));
    }

    fn is_slow(&mut self, path: &Path) -> bool {
        if self
            .mounts_read
            .is_none_or(|when| when.elapsed() > MOUNTS_TRUST)
        {
            let table = std::fs::read_to_string("/proc/self/mountinfo").unwrap_or_default();
            self.mounts = slow_mounts(&table);
            self.mounts_read = Some(Instant::now());
        }
        self.mounts.iter().any(|mount| path.starts_with(mount))
    }
}

fn ask(path: &Path) -> Kind {
    match std::fs::metadata(path) {
        Ok(meta) if meta.is_dir() => Kind::Dir,
        Ok(_) => Kind::File,
        // A link that points nowhere is still something with that name.
        Err(_) if std::fs::symlink_metadata(path).is_ok() => Kind::File,
        Err(error) if error.kind() == std::io::ErrorKind::PermissionDenied => Kind::Hidden,
        Err(_) => Kind::Missing,
    }
}

/// The mount points whose answers come over a network or from a program.
fn slow_mounts(mountinfo: &str) -> Vec<PathBuf> {
    const SLOW: &[&str] = &[
        "nfs", "nfs4", "cifs", "smb3", "smbfs", "autofs", "9p", "afs", "ceph", "ncpfs", "davfs",
    ];
    mountinfo
        .lines()
        .filter_map(|line| {
            let (mount, rest) = line.split_once(" - ")?;
            let kind = rest.split(' ').next()?;
            let slow = SLOW.contains(&kind) || (kind.starts_with("fuse") && kind != "fuseblk");
            let point = mount.split(' ').nth(4)?;
            (slow && point != "/").then(|| PathBuf::from(point.replace("\\040", " ")))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_and_prefixes() {
        let dir = std::env::temp_dir().join(format!("nosh-disk-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("SecLists")).unwrap();
        std::fs::write(dir.join("rockyou.txt"), "").unwrap();
        std::fs::write(dir.join(".hidden"), "").unwrap();
        std::os::unix::fs::symlink("/nowhere/at/all", dir.join("broken")).unwrap();
        let disk = Disk::default();
        assert_eq!(disk.kind(&dir), Kind::Dir);
        assert_eq!(disk.kind(&dir.join("rockyou.txt")), Kind::File);
        assert_eq!(disk.kind(&dir.join("broken")), Kind::File);
        assert_eq!(disk.kind(&dir.join("rock")), Kind::Missing);
        let closed = dir.join("closed");
        std::fs::create_dir(&closed).unwrap();
        let mode = std::os::unix::fs::PermissionsExt::from_mode;
        std::fs::set_permissions(&closed, mode(0o000)).unwrap();
        // Root looks everywhere, as in a container.
        if std::fs::read_dir(&closed).is_err() {
            assert_eq!(disk.kind(&closed.join("x")), Kind::Hidden);
        }
        std::fs::set_permissions(&closed, mode(0o755)).unwrap();
        assert!(disk.any_with_prefix(&dir, "rock".as_ref()));
        assert!(!disk.any_with_prefix(&dir, "x".as_ref()));
        assert!(disk.any_with_prefix(&dir, ".hi".as_ref()));
        assert!(disk.settle(Duration::from_millis(1)));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_slow_disk_answers_later() {
        let dir = std::env::temp_dir().join(format!("nosh-slow-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("list.txt"), "").unwrap();
        let disk = Disk::default();
        {
            let mut state = disk.lock();
            state.mounts = vec![dir.clone()];
            state.mounts_read = Some(Instant::now());
        }
        assert_eq!(disk.kind(&dir.join("list.txt")), Kind::Unknown);
        assert!(disk.listing(&dir).is_empty());
        assert!(disk.settle(Duration::from_secs(2)));
        assert_eq!(disk.kind(&dir.join("list.txt")), Kind::File);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn network_mounts_are_told_apart() {
        let table = "\
24 1 0:22 / / rw,relatime shared:1 - ext4 /dev/sda1 rw
40 24 0:33 / /mnt/my\\040share rw shared:2 - cifs //10.0.0.1/c$ rw
41 24 0:34 / /home/x/remote rw - fuse.sshfs x@y:/ rw
42 24 0:35 / /mnt/usb rw - fuseblk /dev/sdb1 rw
";
        assert_eq!(
            slow_mounts(table),
            [
                PathBuf::from("/mnt/my share"),
                PathBuf::from("/home/x/remote")
            ]
        );
    }
}
