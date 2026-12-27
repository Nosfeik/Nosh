use nosh_config::section::Commands;
use nosh_core::{Call, Decoder, PROTOCOL, Reply, Service, Session, Shared, VERSION, runtime, sys};
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::{Duration, Instant};

/// Enough for the deepest line that is followed, and little for a thread.
const STACK: usize = 1 << 20;
/// A shell that does not read its answers for this long is let go.
const PATIENCE: Duration = Duration::from_millis(500);

pub struct Options {
    /// Where the socket goes.
    pub dir: PathBuf,
    pub settings: Option<PathBuf>,
    /// Without any request for this long, the daemon ends.
    pub idle: Duration,
}

struct Server {
    shared: Arc<Shared>,
    services: HashMap<&'static str, Arc<dyn Service>>,
    /// Each shell connected, and its process.
    sessions: Mutex<Vec<(i32, Weak<Session>)>>,
    started: Instant,
    /// Milliseconds after `started` of the last request.
    used: AtomicU64,
    requests: AtomicU64,
    socket: PathBuf,
}

/// Runs until nobody needs it. Returns at once when there is one already.
pub fn run(options: Options, services: Vec<Arc<dyn Service>>) -> io::Result<()> {
    sys::small_heap();
    sys::private_umask();
    runtime::prepare(&options.dir)?;
    let lock = std::fs::File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(runtime::lock(&options.dir))?;
    if !sys::try_lock(&lock)? {
        return Ok(());
    }
    let socket = runtime::socket(&options.dir);
    // The lock is ours: a socket that is there was left by a dead one.
    match std::fs::remove_file(&socket) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let listener = UnixListener::bind(&socket)?;
    listener.set_nonblocking(true)?;

    // Whoever started us waits for this line. Then nothing ties us to its
    // terminal or its folder any more.
    let _ = io::stdout().write_all(b"ready\n");
    let _ = io::stdout().flush();
    sys::silence_stdio()?;
    std::env::set_current_dir("/")?;

    let mut by_kind: HashMap<&'static str, Arc<dyn Service>> = HashMap::new();
    for service in services {
        for kind in service.kinds() {
            by_kind.insert(kind, service.clone());
        }
    }
    let server = Arc::new(Server {
        shared: Arc::new(Shared::new(options.settings)),
        services: by_kind,
        sessions: Mutex::default(),
        started: Instant::now(),
        used: AtomicU64::new(0),
        requests: AtomicU64::new(0),
        socket,
    });
    let watching = server.clone();
    spawn("settings", move || watching.watch_settings());

    loop {
        let idle = server.idle();
        if idle >= options.idle {
            server.leave();
        }
        if !sys::wait_readable(listener.as_raw_fd(), Some(options.idle - idle))? {
            continue;
        }
        match listener.accept() {
            Ok((stream, _)) => {
                server.sweep();
                let server = server.clone();
                spawn("shell", move || server.serve(stream));
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            // Out of descriptors or the like: it can pass.
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
}

fn spawn(name: &str, work: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new()
        .name(name.to_owned())
        .stack_size(STACK)
        .spawn(work);
}

impl Server {
    fn idle(&self) -> Duration {
        let used = Duration::from_millis(self.used.load(Ordering::Relaxed));
        self.started.elapsed().saturating_sub(used)
    }

    /// The end. The shells see the connection close, and call for another
    /// daemon the next time they need one.
    fn leave(&self) -> ! {
        let _ = std::fs::remove_file(&self.socket);
        std::process::exit(0);
    }

    fn sessions(&self) -> Vec<Arc<Session>> {
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        sessions.retain(|(_, s)| s.strong_count() > 0);
        sessions.iter().filter_map(|(_, s)| s.upgrade()).collect()
    }

    /// Lets go of the shells that died without a word, whose socket a program
    /// they started keeps open.
    fn sweep(&self) {
        let mut sessions = self.sessions.lock().unwrap_or_else(PoisonError::into_inner);
        sessions.retain(|(pid, session)| {
            let Some(session) = session.upgrade() else {
                return false;
            };
            let gone = *pid > 0 && !Path::new("/proc").join(pid.to_string()).exists();
            if gone {
                session.disconnect();
            }
            !gone
        });
    }

    /// One shell, from its first word to its last.
    fn serve(self: Arc<Self>, mut stream: UnixStream) {
        let Ok(peer) = sys::peer(&stream) else { return };
        if peer.uid != sys::uid() && peer.uid != 0 {
            return;
        }
        let ready = stream.set_nonblocking(false).is_ok()
            && stream.set_write_timeout(Some(PATIENCE)).is_ok();
        let Some(out) = stream.try_clone().ok().filter(|_| ready) else {
            return;
        };
        let session = Arc::new(Session::new(self.shared.clone(), out));
        self.sessions
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((peer.pid, Arc::downgrade(&session)));
        let mut decoder = Decoder::default();
        let mut chunk = vec![0u8; 16 * 1024];
        while session.is_open() {
            let read = match stream.read(&mut chunk) {
                Ok(0) => break,
                Ok(read) => read,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => break,
            };
            let now = self.started.elapsed().as_millis();
            self.used
                .store(u64::try_from(now).unwrap_or(u64::MAX), Ordering::Relaxed);
            decoder.push(&chunk[..read]);
            loop {
                match decoder.next_frame() {
                    Ok(Some(frame)) => {
                        self.requests.fetch_add(1, Ordering::Relaxed);
                        self.answer(&session, &frame.kind, frame.id, frame.fields, peer.pid);
                    }
                    Ok(None) => break,
                    Err(error) => {
                        session.send("error", 0, &[error.to_string()]);
                        session.hang_up();
                        break;
                    }
                }
            }
        }
        session.hang_up();
    }

    fn answer(
        self: &Arc<Self>,
        session: &Arc<Session>,
        kind: &str,
        id: u64,
        fields: Vec<Vec<u8>>,
        peer: i32,
    ) {
        session.arrived(kind, id);
        match kind {
            "hello" => {
                // hello: the plugin's version, the protocol, then the context.
                session.shell_mut().apply(fields.get(2..).unwrap_or(&[]));
                let place = if same_files(peer) { "ok" } else { "foreign" };
                let protocol = PROTOCOL.to_string();
                session.send("hello", id, &[VERSION, protocol.as_str(), place]);
                session.send("settings", 0, &self.settings(session));
                let shared = self.shared.clone();
                let path = session.shell().path.clone();
                spawn("warm", move || shared.commands.warm(&path));
            }
            "context" => {
                session.shell_mut().apply(&fields);
                // Its variables are part of its settings, and so is the
                // background of its terminal.
                let matters = |f: &Vec<u8>| matches!(f.as_slice(), b"variables" | b"background");
                if fields.iter().step_by(2).any(matters) {
                    session.send("settings", 0, &self.settings(session));
                }
            }
            "var" => session.shell_mut().apply_vars(&fields),
            "config" => {
                if fields.first().is_some_and(|f| f == b"reload") {
                    self.reload();
                }
                session.send("config", id, &self.config());
            }
            "status" => session.send("status", id, &self.status()),
            // The shell ends, though what it started may still hold its end.
            "bye" => session.hang_up(),
            "quit" => {
                // Before the answer: whoever asked may look for it at once.
                let _ = std::fs::remove_file(&self.socket);
                session.send("quit", id, &[""; 0]);
                self.leave();
            }
            _ => match self.services.get(kind) {
                Some(service) if service.slow(kind) => {
                    let (service, session) = (service.clone(), session.clone());
                    let kind = kind.to_owned();
                    spawn("request", move || {
                        call(&*service, &session, &kind, id, &fields);
                    });
                }
                Some(service) => call(&**service, session, kind, id, &fields),
                None => session.send("error", id, &["unknown request", kind]),
            },
        }
    }

    /// What the zsh side has to know of the settings, in pairs. It gets them
    /// again with every change, and that is how it knows to paint again.
    fn settings(&self, session: &Session) -> Vec<String> {
        let config = session.config();
        let highlight = config.line.commands != Commands::Off;
        vec![
            "generation".to_owned(),
            self.shared.settings.generation().to_string(),
            "highlight".to_owned(),
            u8::from(highlight).to_string(),
        ]
    }

    /// The settings file, the generation of its values, and what is wrong
    /// with it, a line each.
    fn config(&self) -> Vec<String> {
        let settings = &self.shared.settings;
        let problems = settings.problems();
        vec![
            settings
                .path()
                .map_or(String::new(), |p| p.to_string_lossy().into_owned()),
            settings.generation().to_string(),
            problems
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n"),
        ]
    }

    fn reload(&self) {
        if self.shared.settings.reload() {
            for session in self.sessions() {
                session.send("settings", 0, &self.settings(&session));
            }
        }
    }

    /// Follows the settings file for as long as the daemon lives.
    fn watch_settings(&self) {
        let Ok(watcher) = sys::Watcher::new() else {
            return;
        };
        loop {
            for file in self.shared.settings.watched() {
                // The file may be a link, and its folder may not exist yet.
                let real = std::fs::canonicalize(file).ok();
                for file in real.iter().map(PathBuf::as_path).chain([file]) {
                    if let Some(folder) = file.ancestors().skip(1).find(|f| f.is_dir()) {
                        let _ = watcher.add(folder);
                    }
                }
            }
            if self.shared.settings.stale() {
                self.reload();
                continue;
            }
            if watcher.wait().is_err() {
                return;
            }
            // Editors write in several steps: look when they are done.
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn status(&self) -> Vec<String> {
        let pair = |k: &str, v: String| [k.to_owned(), v];
        [
            pair("version", VERSION.to_owned()),
            pair("build", build()),
            pair("pid", std::process::id().to_string()),
            pair("uptime", self.started.elapsed().as_secs().to_string()),
            pair("shells", self.sessions().len().to_string()),
            pair(
                "requests",
                self.requests.load(Ordering::Relaxed).to_string(),
            ),
            pair("memory", sys::memory().unwrap_or(0).to_string()),
            pair(
                "config-problems",
                self.shared.settings.problems().len().to_string(),
            ),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

fn call(service: &dyn Service, session: &Arc<Session>, kind: &str, id: u64, fields: &[Vec<u8>]) {
    let call = Call {
        session,
        kind,
        id,
        fields,
    };
    match service.call(call) {
        Reply::Fields(fields) => session.send(kind, id, &fields),
        Reply::Error(reason) => session.send("error", id, &[reason.as_str(), kind]),
        Reply::Later => {}
    }
}

/// Whether the shell sees the same disk as us. A container that shares the
/// host's runtime folder reaches this socket, but its files are others.
fn same_files(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    let space = |who: &str| std::fs::read_link(Path::new("/proc").join(who).join("ns/mnt")).ok();
    match (space(&pid.to_string()), space("self")) {
        (Some(theirs), Some(ours)) => theirs == ours,
        _ => true,
    }
}

/// What tells two builds of the same version apart: the file's date and size.
pub(crate) fn build() -> String {
    use std::os::unix::fs::MetadataExt;
    static BUILD: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    BUILD
        .get_or_init(|| {
            std::fs::metadata("/proc/self/exe").map_or_else(
                |_| String::new(),
                |m| format!("{}.{}.{}", m.mtime(), m.mtime_nsec(), m.size()),
            )
        })
        .clone()
}
