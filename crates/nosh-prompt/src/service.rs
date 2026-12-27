//! The `prompt` request of the daemon, and the prompts it sends without being
//! asked: git finished, the VPN went away.

use crate::draw::{Drawn, draw, rest};
use crate::facts::{Canvas, Facts, logo};
use crate::folders::Folders;
use crate::git::{self, Repositories};
use crate::text::Text;
use crate::tunnel::{self, Tunnels};
use nosh_config::{Color, Depth, Theme, Token};
use nosh_core::{Call, Reply, Service, Session};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, Once, OnceLock, PoisonError, Weak};

/// What the shell says of itself and of the command that just ended.
#[derive(Debug, Clone, Default)]
struct Ask {
    cwd: PathBuf,
    columns: usize,
    indent: usize,
    pictures: bool,
    code: i32,
    /// Milliseconds.
    took: u64,
    jobs: usize,
    root: bool,
    remote: String,
    target: String,
    engagement: String,
    engagement_folder: PathBuf,
}

impl Ask {
    /// After the reason (`new` or `again`), in this order.
    fn read(call: &Call<'_>) -> Self {
        let path = |field| {
            use std::os::unix::ffi::OsStrExt;
            let bytes = call.fields.get(field).map_or(&[][..], Vec::as_slice);
            PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
        };
        Self {
            cwd: path(1),
            columns: call.number(2),
            indent: call.number(3),
            pictures: call.text(4) != "0",
            code: call.text(5).parse().unwrap_or(0),
            took: call.number(6) as u64,
            jobs: call.number(7),
            root: call.text(8) == "1",
            remote: call.text(9),
            target: call.text(10),
            engagement: call.text(11),
            engagement_folder: path(12),
        }
    }
}

/// A shell with a prompt on the screen.
struct Live {
    session: Weak<Session>,
    now: Mutex<Now>,
}

#[derive(Default)]
struct Now {
    /// Its last request.
    id: u64,
    ask: Ask,
    sent: Vec<Vec<u8>>,
}

#[derive(Default)]
struct Inner {
    live: Mutex<Vec<Arc<Live>>>,
    folders: Folders,
    repositories: Arc<Repositories>,
    tunnels: Tunnels,
    watching: Once,
}

#[derive(Default)]
pub struct PromptService {
    inner: Arc<Inner>,
}

impl Service for PromptService {
    fn kinds(&self) -> &'static [&'static str] {
        &["prompt"]
    }

    /// Fields: `new` after a command or `again` to draw the same one, and
    /// those of [`Ask`]. Answer: see [`fields`]. It can come again with the
    /// same number, when something is known better.
    fn call(&self, call: Call<'_>) -> Reply {
        let inner = &self.inner;
        inner.watch(call.session);
        let ask = Ask::read(&call);
        let live = inner.live(call.session);
        let place = {
            let shell = call.session.shell();
            git::find(&ask.cwd, &shell.home, &call.session.shared.disk)
        };
        {
            let mut now = live.now.lock().unwrap_or_else(PoisonError::into_inner);
            (now.id, now.ask) = (call.id, ask);
            now.sent.clear();
        }
        if let Some(place) = place.filter(|_| call.text(0) == "new") {
            // Who is in the same repository sees the same.
            let inner = Arc::downgrade(inner);
            self.inner.repositories.refresh(&place, move || {
                if let Some(inner) = inner.upgrade() {
                    inner.tell_all();
                }
            });
        }
        inner.tell(&live, call.session);
        Reply::Later
    }
}

impl Inner {
    fn live(&self, session: &Arc<Session>) -> Arc<Live> {
        let mut all = self.live.lock().unwrap_or_else(PoisonError::into_inner);
        let mine = Arc::downgrade(session);
        if let Some(live) = all.iter().find(|l| l.session.ptr_eq(&mine)) {
            return live.clone();
        }
        all.retain(|l| l.session.strong_count() > 0);
        let live = Arc::new(Live {
            session: mine,
            now: Mutex::default(),
        });
        all.push(live.clone());
        live
    }

    /// Works out the prompt of a shell and sends it if it is not the one it
    /// has. One at a time for each shell, so that the last to arrive is the
    /// one that knows more.
    fn tell(&self, live: &Live, session: &Arc<Session>) {
        let mut now = live.now.lock().unwrap_or_else(PoisonError::into_inner);
        let fields = self.fields(&now.ask, session);
        if fields != now.sent {
            session.send("prompt", now.id, &fields);
            now.sent = fields;
        }
    }

    fn tell_all(&self) {
        let all = self
            .live
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        for live in all {
            if let Some(session) = live.session.upgrade().filter(|s| s.is_open()) {
                self.tell(&live, &session);
            }
        }
    }

    /// From the first prompt on, somebody listens to the network.
    fn watch(self: &Arc<Self>, session: &Arc<Session>) {
        self.watching.call_once(|| {
            let (inner, shared) = (Arc::downgrade(self), session.shared.clone());
            let _ = std::thread::Builder::new()
                .name("network".to_owned())
                .stack_size(256 * 1024)
                .spawn(move || {
                    let _ = tunnel::watch(|| {
                        shared.net.forget();
                        if let Some(inner) = inner.upgrade() {
                            inner.tell_all();
                        }
                    });
                });
        });
    }

    fn facts(&self, ask: &Ask, session: &Session) -> Facts {
        let shared = &session.shared;
        let home = session.shell().home.clone();
        let some = |text: &String| Some(text.clone()).filter(|t| !t.is_empty());
        let place = git::find(&ask.cwd, &home, &shared.disk);
        let engagement = Some(ask.engagement_folder.as_path()).filter(|f| f.is_absolute());
        let mut whole: Vec<&Path> = engagement.into_iter().collect();
        whole.extend(place.as_ref().map(|p| p.work.as_path()));
        let inside = match engagement {
            Some(folder) => ask.cwd.starts_with(folder),
            None => ask.cwd.iter().any(|part| *part == *ask.engagement),
        };
        let target = crate::facts::target(&ask.target);
        let slow = u64::from(session.config().prompt.slow);
        Facts {
            folder: self.folders.folder(&ask.cwd, &home, &whole, &shared.disk),
            git: place.and_then(|p| self.repositories.now(&p)),
            failed: Some(ask.code).filter(|c| *c != 0),
            took: Some(ask.took / 1000).filter(|t| *t >= slow && *t > 0),
            jobs: ask.jobs,
            root: ask.root && here().container.is_none(),
            container: here().container.clone(),
            remote: some(&ask.remote),
            tunnel: self
                .tunnels
                .state(shared, target.is_some().then_some(ask.target.as_str())),
            target,
            outside: some(&ask.engagement).filter(|_| !inside),
        }
    }

    fn fields(&self, ask: &Ask, session: &Session) -> Vec<Vec<u8>> {
        let facts = self.facts(ask, session);
        let (config, theme) = (session.config(), session.theme());
        let canvas = Canvas {
            columns: ask.columns,
            indent: ask.indent,
            pictures: ask.pictures,
            logo: here().logo,
        };
        let drawn = draw(&facts, &config, &theme, &canvas);
        let wide = session.shell().multibyte;
        let mut fields = fields(&drawn, &theme, wide);
        let rest = rest(&facts, &config, &theme, &canvas);
        let [good, bad] = &rest.mark;
        let [then, else_] = &rest.arrow;
        let mut rest =
            [good, bad, &rest.dir, then, else_, &rest.result].map(|text| text.zsh(&theme, wide));
        // The folder, which zsh writes by itself.
        rest[2] = rest[2].replace('~', "%~");
        fields.insert(4, u8::from(config.prompt.spacing).to_string());
        fields.insert(5, cursor(&theme));
        fields.insert(6, rest.join("\n"));
        fields.into_iter().map(String::into_bytes).collect()
    }
}

/// The answer, and with it all that zsh needs until Enter:
///
/// - 0: what is before the command.
/// - 1: the column where the command starts.
/// - 2: what it shrinks to.
/// - 3: the line under the command, or nothing.
/// - 4: `1` with an empty line before it.
/// - 5: the color of the cursor, or nothing.
/// - 6: what zsh draws when nobody answers, in six lines: the mark after
///   something that went well and something that did not, the folder, `❯` in
///   the same two ways, and the code of what did not, with `@` for it.
/// - 7 on, in pairs: the right side from all of it to the least, its width
///   and it.
fn fields(drawn: &Drawn, theme: &Theme, wide: bool) -> Vec<String> {
    let zsh = |text: &Text| text.zsh(theme, wide);
    let mut left = drawn.above.as_ref().map_or(String::new(), zsh);
    if drawn.above.is_some() {
        left.push('\n');
    }
    left.push_str(&zsh(&drawn.left));
    let mut fields = vec![
        left,
        drawn.at().to_string(),
        zsh(&drawn.past),
        drawn.below.as_ref().map_or(String::new(), zsh),
    ];
    for step in &drawn.right {
        fields.push(step.width().to_string());
        fields.push(zsh(step));
    }
    fields
}

fn cursor(theme: &Theme) -> String {
    match theme.palette.color(Token::Accent) {
        Color::Rgb(rgb) if theme.depth == Depth::True => rgb.to_string(),
        _ => String::new(),
    }
}

/// What does not change while the daemon lives.
struct Here {
    container: Option<String>,
    logo: char,
}

fn here() -> &'static Here {
    static HERE: OnceLock<Here> = OnceLock::new();
    HERE.get_or_init(|| {
        let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        let id = distribution(&release);
        let boxed = ["/.dockerenv", "/run/.containerenv"]
            .iter()
            .any(|f| Path::new(f).exists());
        let host = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
        Here {
            container: boxed.then(|| container(host.trim(), &id)),
            logo: logo(&id),
        }
    })
}

fn distribution(release: &str) -> String {
    let id = release.lines().find_map(|l| l.strip_prefix("ID="));
    id.unwrap_or_default().trim_matches('"').to_owned()
}

/// The name of a container: the one it was given, or its distribution when
/// Docker made one up.
fn container(host: &str, distribution: &str) -> String {
    let made_up = host.len() == 12 && host.bytes().all(|b| b.is_ascii_hexdigit());
    if host.is_empty() || made_up {
        return Some(distribution)
            .filter(|d| !d.is_empty())
            .unwrap_or("linux")
            .to_owned();
    }
    let name = host.strip_prefix("exegol-").unwrap_or(host);
    crate::text::middle(name, 24)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_name_of_a_container() {
        for (host, name) in [
            ("exegol-hacking", "hacking"),
            ("nosh-lab", "nosh-lab"),
            ("9f1c2d3e4a5b", "kali"),
            ("", "kali"),
        ] {
            assert_eq!(container(host, "kali"), name);
        }
        assert_eq!(container("9f1c2d3e4a5b", ""), "linux");
        assert_eq!(
            distribution("NAME=\"Kali\"\nID=kali\nID_LIKE=debian\n"),
            "kali"
        );
        assert_eq!(distribution("ID=\"opensuse-leap\"\n"), "opensuse-leap");
    }
}
