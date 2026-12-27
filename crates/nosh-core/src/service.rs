//! What a feature of the daemon looks like. Each feature implements
//! [`Service`] in its own crate and is listed once in `crates/nosh/src/main.rs`.

use crate::commands::Commands;
use crate::disk::Disk;
use crate::frame;
use crate::net::Net;
use crate::shell::Shell;
use nosh_config::{Config, Mode, Store, Theme};
use std::collections::HashMap;
use std::io::Write;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// What all the shells and all the features have in common.
pub struct Shared {
    pub commands: Commands,
    pub disk: Disk,
    pub net: Net,
    /// The settings file in force. Ask it each time instead of keeping a
    /// copy: it can change while the shells are open.
    pub settings: Store,
}

impl Shared {
    pub fn new(settings: Option<PathBuf>) -> Self {
        Self {
            commands: Commands::default(),
            disk: Disk::default(),
            net: Net::default(),
            settings: Store::new(settings),
        }
    }
}

/// One shell connected to the daemon.
pub struct Session {
    pub shared: Arc<Shared>,
    shell: RwLock<Shell>,
    out: Option<Mutex<UnixStream>>,
    open: AtomicBool,
    latest: Mutex<HashMap<String, u64>>,
    look: Mutex<Option<Look>>,
}

/// What the settings come to for one shell, and the generations of the
/// settings and of the shell it was worked out for.
#[derive(Clone)]
struct Look {
    when: (u64, u64),
    config: Arc<Config>,
    theme: Arc<Theme>,
}

impl Session {
    pub fn new(shared: Arc<Shared>, out: UnixStream) -> Self {
        Self {
            shared,
            shell: RwLock::default(),
            out: Some(Mutex::new(out)),
            open: AtomicBool::new(true),
            latest: Mutex::default(),
            look: Mutex::default(),
        }
    }

    /// A shell that is not there, for tests and for `nosh paint`.
    pub fn offline(shell: Shell) -> Self {
        Self {
            shared: Arc::new(Shared::new(None)),
            shell: RwLock::new(shell),
            out: None,
            open: AtomicBool::new(false),
            latest: Mutex::default(),
            look: Mutex::default(),
        }
    }

    pub fn shell(&self) -> RwLockReadGuard<'_, Shell> {
        self.shell.read().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn shell_mut(&self) -> RwLockWriteGuard<'_, Shell> {
        self.shell.write().unwrap_or_else(PoisonError::into_inner)
    }

    /// The settings in force in this shell: the file, and its variables over
    /// it. Ask each time: they can change while it is open.
    pub fn config(&self) -> Arc<Config> {
        self.look().config
    }

    /// The colors in force in this shell and its terminal.
    pub fn theme(&self) -> Arc<Theme> {
        self.look().theme
    }

    /// Worked out again only when something changes.
    fn look(&self) -> Look {
        let settings = &self.shared.settings;
        let shell = self.shell();
        let when = (settings.generation(), shell.generation);
        let mut known = self.look.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(look) = known.as_ref().filter(|l| l.when == when) {
            return look.clone();
        }
        let config = settings.config_for(&shell.variables);
        let system = Mode::of_background(&shell.background);
        let system = system.unwrap_or_else(|| settings.system_mode());
        let look = Look {
            when,
            theme: Arc::new(Theme::new(&config, system, shell.depth)),
            config: Arc::new(config),
        };
        *known = Some(look.clone());
        look
    }

    /// Sends a frame to the shell, from any thread and at any time: an answer
    /// that took long, or a second and better one to the same request.
    pub fn send<F: AsRef<[u8]>>(&self, kind: &str, id: u64, fields: &[F]) {
        let Some(out) = &self.out else { return };
        if !self.open.load(Ordering::Relaxed) {
            return;
        }
        let bytes = frame::encode(kind, id, fields);
        let mut out = out.lock().unwrap_or_else(PoisonError::into_inner);
        // A shell that does not read (stopped, stuck) must not hold us: the
        // stream has a write timeout, and one failure ends the session.
        if out.write_all(&bytes).is_err() {
            self.close(&out);
        }
    }

    fn close(&self, out: &UnixStream) {
        self.open.store(false, Ordering::Relaxed);
        let _ = out.shutdown(std::net::Shutdown::Both);
    }

    /// Whether the shell is still there. Long work should ask now and then.
    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::Relaxed)
    }

    /// Closes the connection from outside its thread, which then ends.
    pub fn disconnect(&self) {
        if let Some(out) = &self.out {
            self.close(&out.lock().unwrap_or_else(PoisonError::into_inner));
        }
    }

    pub fn hang_up(&self) {
        self.open.store(false, Ordering::Relaxed);
    }

    /// Notes that `id` is the newest request of its kind.
    pub fn arrived(&self, kind: &str, id: u64) {
        let mut latest = self.latest.lock().unwrap_or_else(PoisonError::into_inner);
        match latest.get_mut(kind) {
            Some(known) => *known = id,
            None => {
                latest.insert(kind.to_owned(), id);
            }
        }
    }

    /// Whether a newer request of the same kind came after `id`, so that its
    /// answer would be thrown away.
    pub fn superseded(&self, kind: &str, id: u64) -> bool {
        self.latest
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(kind)
            .is_some_and(|latest| *latest > id)
    }
}

/// One request.
pub struct Call<'a> {
    pub session: &'a Arc<Session>,
    pub kind: &'a str,
    pub id: u64,
    pub fields: &'a [Vec<u8>],
}

impl Call<'_> {
    pub fn text(&self, field: usize) -> String {
        self.fields
            .get(field)
            .map(|f| String::from_utf8_lossy(f).into_owned())
            .unwrap_or_default()
    }

    pub fn number(&self, field: usize) -> usize {
        self.fields
            .get(field)
            .and_then(|f| std::str::from_utf8(f).ok())
            .and_then(|f| f.parse().ok())
            .unwrap_or(0)
    }
}

pub enum Reply {
    /// Answers with a frame of the same kind and id.
    Fields(Vec<Vec<u8>>),
    /// The service answers by itself with [`Session::send`].
    Later,
    /// Answers with an `error` frame.
    Error(String),
}

pub trait Service: Send + Sync {
    /// The request kinds this service answers.
    fn kinds(&self) -> &'static [&'static str];

    /// Whether this kind may take long. It then runs in its own thread, and
    /// the keystrokes that come meanwhile do not wait behind it.
    fn slow(&self, _kind: &str) -> bool {
        false
    }

    fn call(&self, call: Call<'_>) -> Reply;
}
