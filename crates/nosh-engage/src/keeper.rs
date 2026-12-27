//! Holds what is in force in the daemon, and tells the shells when it changes.

use crate::current::Current;
use crate::folder::{self, Folder};
use crate::tunnel;
use nosh_core::net::Net;
use nosh_core::{Session, Shared, runtime};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock, Weak};
use std::time::{Duration, SystemTime};

/// The file with what is in force, for a shell that has no daemon to ask:
/// what goes in the frame, joined with NUL.
pub const SNAPSHOT: &str = "engage";

#[derive(Default)]
pub struct Keeper {
    state: RwLock<Arc<Current>>,
    /// Held while it is worked out, so that it is only done once.
    work: Mutex<Work>,
    shells: Mutex<Vec<Weak<Session>>>,
    watching: AtomicBool,
}

#[derive(Default)]
struct Work {
    /// The files it was read from, and how they were.
    seen: Option<[(PathBuf, Mark); 2]>,
}

type Mark = Option<(SystemTime, u64)>;

fn mark(path: PathBuf) -> (PathBuf, Mark) {
    let meta = std::fs::metadata(&path).ok();
    let mark = meta.and_then(|m| Some((m.modified().ok()?, m.len())));
    (path, mark)
}

/// The one of this process.
pub fn keeper() -> &'static Arc<Keeper> {
    static KEEPER: OnceLock<Arc<Keeper>> = OnceLock::new();
    KEEPER.get_or_init(Arc::default)
}

impl Keeper {
    pub fn current(&self) -> Arc<Current> {
        self.state
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// One more shell to tell.
    pub fn add(&self, session: &Arc<Session>) {
        let mut shells = self.shells.lock().unwrap_or_else(PoisonError::into_inner);
        shells.retain(|s| s.strong_count() > 0);
        if !shells.iter().any(|s| s.as_ptr() == Arc::as_ptr(session)) {
            shells.push(Arc::downgrade(session));
        }
    }

    /// Reads the files again if they are not the ones read last: three `stat`
    /// when nothing changed.
    pub fn refresh(self: &Arc<Self>, shared: &Arc<Shared>) {
        if !self.watching.swap(true, Ordering::Relaxed) {
            self.clone().watch(shared.clone());
        }
        self.work_out(shared, false);
    }

    fn work_out(&self, shared: &Shared, network: bool) {
        let Some(folder) = Folder::find(&shared.settings.config().engage) else {
            return;
        };
        let mut work = self.work.lock().unwrap_or_else(PoisonError::into_inner);
        let name = folder.current();
        let seen = [mark(folder.current_file()), mark(folder.file(&name))];
        if !network && work.seen.as_ref() == Some(&seen) {
            return;
        }
        work.seen = Some(seen);
        // A file half edited: what there was stays until it can be read.
        let Ok(engagement) = folder.read(&name) else {
            return;
        };
        let before = self.current();
        let mut now = Current::new(&folder, &name, engagement, &Net::default().interfaces());
        now.lost = lost(&before, &now);
        now.generation = before.generation;
        if now.same(&before) && before.generation > 0 {
            return;
        }
        now.generation = before.generation + 1;
        let now = Arc::new(now);
        *self.state.write().unwrap_or_else(PoisonError::into_inner) = now.clone();
        let _ = snapshot(&runtime::dir(), &now);
        self.tell(&now);
    }

    fn tell(&self, now: &Current) {
        let shells: Vec<Arc<Session>> = self
            .shells
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter_map(Weak::upgrade)
            .collect();
        let pairs = now.pairs();
        for shell in shells {
            shell.send("engage", 0, &pairs);
        }
    }

    /// Follows the network for as long as the daemon lives, asleep in between.
    fn watch(self: Arc<Self>, shared: Arc<Shared>) {
        let _ = std::thread::Builder::new()
            .name("tunnel".to_owned())
            .stack_size(256 * 1024)
            .spawn(move || {
                let Ok(watcher) = tunnel::Watcher::new() else {
                    return;
                };
                // What changed before there was anybody to hear it.
                self.work_out(&shared, true);
                while watcher.wait().is_ok() {
                    // A VPN comes up in several steps.
                    std::thread::sleep(Duration::from_millis(50));
                    self.work_out(&shared, true);
                }
            });
    }
}

/// The interface that went while there was a target to reach through it. It
/// stays said until another comes, or the target is another.
fn lost(before: &Current, now: &Current) -> Option<String> {
    let same = now.target.is_some() && now.target == before.target;
    if now.tunnel.is_some() || !same {
        return None;
    }
    before
        .tunnel
        .as_ref()
        .map(|t| t.name.clone())
        .or_else(|| before.lost.clone())
}

pub fn snapshot(dir: &Path, now: &Current) -> std::io::Result<()> {
    folder::write(&dir.join(SNAPSHOT), &now.pairs().join("\0"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::target::Target;
    use nosh_core::net::Interface;

    #[test]
    fn a_tunnel_that_falls_is_said() {
        let state = |target: &str, tunnel: bool| Current {
            target: Target::parse(target).ok(),
            tunnel: tunnel.then(|| Interface {
                name: "tun0".to_owned(),
                address: "10.10.14.7".parse().unwrap(),
            }),
            ..Current::default()
        };
        let up = state("10.10.11.42", true);
        let mut down = state("10.10.11.42", false);
        assert_eq!(lost(&up, &down).as_deref(), Some("tun0"));
        down.lost = lost(&up, &down);
        assert_eq!(
            lost(&down, &state("10.10.11.42", false)).as_deref(),
            Some("tun0")
        );
        assert_eq!(lost(&down, &up), None, "it is back");
        assert_eq!(
            lost(&down, &state("10.10.11.43", false)),
            None,
            "another target"
        );
        assert_eq!(lost(&state("", true), &state("", false)), None, "no target");
    }
}
