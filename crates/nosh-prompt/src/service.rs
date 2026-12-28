//! The `prompt` request of the daemon, and the prompts it sends without being
//! asked: git finished, the VPN went away.

pub mod measure;

use crate::draw::{Drawn, draw, rest};
use crate::facts::{Canvas, Facts, logo};
use crate::folders::Folders;
use crate::git::{self, Repositories};
use crate::piece::{Around, Cost, Does, Files, Here, Known, Later, Said, inside, kind, vars, with};
use crate::text::Text;
use crate::tunnel::{self, Tunnels};
use nosh_config::section::shape::Keep;
use nosh_config::section::{Piece, Prompt};
use nosh_config::{Color, Config, Depth, Theme, Token};
use nosh_core::{Call, Reply, Service, Session};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Once, OnceLock, PoisonError, Weak};
use std::time::{Duration, Instant};

/// What the slow pieces find out comes in bursts, a thread for each: the first
/// one waits this long for the others, and the prompt is drawn once.
const BURST: Duration = Duration::from_millis(2);
/// In another folder a slow piece goes on saying the same for this long while
/// it finds out, so that nothing goes and comes back. No more: it is of a
/// folder one is not in.
const HOLD: Duration = Duration::from_millis(100);

/// What the shell says of itself and of the command that just ended.
///
/// One more thing to know needs no field here: `_nosh_p_ask`, in the shell, puts
/// `name=value` after the others and it arrives in `vars`. There are
/// `pipestatus`, the codes of a pipe (`0 1 0`); `packed`, with a shell that takes
/// the right side in one field; and `wants`, which list of variables it has.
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
    /// The words the shell says things in.
    english: bool,
    /// The command of the line being typed that some piece waits for.
    typed: String,
    /// The shell knows of the fields from here on. One that was open before
    /// they were there does not, and is answered as always.
    knows: bool,
    /// Whether a command ran, or this is a line that was left empty.
    ran: bool,
    /// The variables the pieces read that are set, and those things.
    vars: BTreeMap<String, String>,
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
            knows: call.fields.len() > 13,
            english: call.text(13) == "en",
            typed: call.text(14),
            ran: call.text(15) == "1",
            vars: (16..call.fields.len())
                .filter_map(|field| {
                    let text = call.text(field);
                    let (name, value) = text.split_once('=')?;
                    Some((name.to_owned(), value.to_owned()))
                })
                .collect(),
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
    /// The folder of the prompt before this one, and whether it was another.
    before: PathBuf,
    moved: bool,
    /// What the slow pieces said last: it is said until they answer in a new
    /// folder, so that nothing goes and comes back.
    said: BTreeMap<Piece, Said>,
    /// When the last command ended.
    since: Option<Instant>,
    /// Something of `said` was of before, and has to go if nobody corrects it.
    holding: bool,
    fixed: Option<Fixed>,
    /// Its repository. Looking for it is a question to the disk for each
    /// folder above.
    place: Option<git::Place>,
}

/// The part of an answer that only changes with the settings and the shell.
struct Fixed {
    config: Arc<Config>,
    theme: Arc<Theme>,
    /// Root, and whether there are drawings.
    of: (bool, bool),
    /// The fields 4 to 8.
    fields: [String; 5],
}

#[derive(Default)]
struct Inner {
    live: Mutex<Vec<Arc<Live>>>,
    folders: Folders,
    repositories: Arc<Repositories>,
    tunnels: Tunnels,
    files: Arc<Files>,
    later: Arc<Later>,
    watching: Once,
    /// Somebody is about to tell everybody.
    soon: AtomicBool,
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
            if call.text(0) == "new" {
                now.moved = now.before != ask.cwd;
                now.before.clone_from(&ask.cwd);
                now.since = Some(Instant::now());
            }
            (now.id, now.ask) = (call.id, ask);
            now.place.clone_from(&place);
            now.sent.clear();
        }
        if let Some(place) = place.filter(|_| call.text(0) == "new") {
            // Who is in the same repository sees the same.
            let inner = Arc::downgrade(inner);
            self.inner.repositories.refresh(&place, move || {
                if let Some(inner) = inner.upgrade() {
                    inner.tell_soon();
                }
            });
        }
        if inner.tell(&live, call.session, call.text(0) == "new") {
            inner.let_go(&live);
        }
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
    /// one that knows more. `look`: what is slow is looked at again. Whether it
    /// has something of before that has to go.
    fn tell(self: &Arc<Self>, live: &Live, session: &Arc<Session>, look: bool) -> bool {
        let mut now = live.now.lock().unwrap_or_else(PoisonError::into_inner);
        let before = std::mem::take(&mut now.holding);
        let fields = self.fields(&mut now, session, look);
        if fields != now.sent {
            session.send("prompt", now.id, &fields);
            now.sent = fields;
        }
        now.holding && !before
    }

    /// Draws the prompt of a shell again when what it says of before has been
    /// there long enough.
    fn let_go(self: &Arc<Self>, live: &Arc<Live>) {
        let (inner, live) = (Arc::downgrade(self), Arc::downgrade(live));
        let _ = std::thread::Builder::new()
            .name("hold".to_owned())
            .stack_size(256 * 1024)
            .spawn(move || {
                std::thread::sleep(HOLD);
                if let (Some(inner), Some(live)) = (inner.upgrade(), live.upgrade())
                    && let Some(session) = live.session.upgrade().filter(|s| s.is_open())
                {
                    inner.tell(&live, &session, false);
                }
            });
    }

    /// The same as [`Self::tell_all`], once for all that comes together. From
    /// a thread that nobody waits for.
    fn tell_soon(self: &Arc<Self>) {
        if self.soon.swap(true, Ordering::AcqRel) {
            return;
        }
        std::thread::sleep(BURST);
        self.soon.store(false, Ordering::Release);
        self.tell_all();
    }

    fn tell_all(self: &Arc<Self>) {
        let all = self
            .live
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        for live in all {
            if let Some(session) = live.session.upgrade().filter(|s| s.is_open()) {
                self.tell(&live, &session, false);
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

    fn facts(self: &Arc<Self>, now: &mut Now, session: &Session, look: bool) -> Facts {
        let ask = &now.ask;
        let shared = &session.shared;
        let home = session.shell().home.clone();
        let some = |text: &String| Some(text.clone()).filter(|t| !t.is_empty());
        let place = now.place.clone();
        let engagement = Some(ask.engagement_folder.as_path()).filter(|f| f.is_absolute());
        let mut whole: Vec<&Path> = engagement.into_iter().collect();
        whole.extend(place.as_ref().map(|p| p.work.as_path()));
        let inside = match engagement {
            Some(folder) => ask.cwd.starts_with(folder),
            None => ask.cwd.iter().any(|part| *part == *ask.engagement),
        };
        let target = crate::facts::target(&ask.target);
        let (tunnel, tunnels) = self
            .tunnels
            .state(shared, target.is_some().then_some(ask.target.as_str()));
        let config = session.config();
        let slow = u64::from(config.prompt.slow);
        let mut facts = Facts {
            folder: self.folders.folder(&ask.cwd, &home, &whole, &shared.disk),
            git: place.and_then(|p| self.repositories.now(&p)),
            failed: Some(ask.code).filter(|c| *c != 0),
            pipe: crate::facts::codes(ask.vars.get("pipestatus").map_or("", String::as_str)),
            took: Some(ask.took / 1000).filter(|t| *t >= slow && *t > 0),
            jobs: ask.jobs,
            root: ask.root && here().container.is_none(),
            container: here().container.clone(),
            remote: some(&ask.remote),
            tunnel,
            tunnels,
            target,
            outside: some(&ask.engagement).filter(|_| !inside),
            ran: ask.ran.then_some(ask.took),
            hidden: self.hidden(&config.prompt, ask, session),
            ..Facts::default()
        };
        facts.said = self.said(&config.prompt, now, session, look, &facts);
        facts
    }

    /// The pieces that are not for this folder or for this line.
    fn hidden(&self, config: &Prompt, ask: &Ask, session: &Session) -> BTreeSet<Piece> {
        let mut hidden = BTreeSet::new();
        for piece in &config.wanted() {
            let commands = with(config, *piece);
            let typed = || {
                let shell = session.shell();
                let runs = runs(&ask.typed, &shell.aliases);
                commands.contains(&runs)
            };
            let places = inside(config, *piece);
            let there = || {
                let home = &session.shell().home;
                places
                    .iter()
                    .any(|place| near(place, &ask.cwd, home, &session.shared.disk))
            };
            if !commands.is_empty() && !typed() || !places.is_empty() && !there() {
                hidden.insert(*piece);
            }
        }
        hidden
    }

    /// What the pieces that find it out have to say.
    fn said(
        self: &Arc<Self>,
        config: &Prompt,
        now: &mut Now,
        session: &Session,
        look: bool,
        facts: &Facts,
    ) -> BTreeMap<Piece, Said> {
        let mut said = BTreeMap::new();
        let mut here = None;
        for piece in &config.wanted() {
            let kind = kind(*piece);
            let Does::Find(find) = kind.does else {
                continue;
            };
            if facts.hidden.contains(piece) {
                continue;
            }
            // Only if some piece needs it.
            let here = here.get_or_insert_with(|| {
                let shell = session.shell();
                Arc::new(Here {
                    cwd: now.ask.cwd.clone(),
                    home: shell.home.clone(),
                    path: shell.path.clone(),
                    ran: facts.ran,
                    slow: config.slow,
                    shared: session.shared.clone(),
                    files: self.files.clone(),
                })
            });
            let patient = matches!(kind.cost, Cost::Slow { .. });
            let around = Around::new(here, kind, &now.ask.vars, config.of(*piece), patient);
            let answer = match kind.cost {
                Cost::Free | Cost::File => find(&around),
                Cost::Slow { trust } => {
                    let inner = Arc::downgrade(self);
                    let changed = move || {
                        if let Some(inner) = inner.upgrade() {
                            inner.tell_soon();
                        }
                    };
                    let known = self.later.ask(*piece, around, find, (look, trust), changed);
                    match known {
                        Known::Yes(answer) => {
                            match &answer {
                                Some(answer) => now.said.insert(*piece, answer.clone()),
                                None => now.said.remove(piece),
                            };
                            answer
                        }
                        Known::NotYet => {
                            let good = now.since.is_some_and(|since| since.elapsed() < HOLD);
                            let old = now.said.get(piece).filter(|_| good).cloned();
                            now.holding |= old.is_some();
                            old
                        }
                    }
                }
            };
            said.extend(answer.map(|answer| (*piece, answer)));
        }
        said
    }

    fn fields(self: &Arc<Self>, now: &mut Now, session: &Session, look: bool) -> Vec<Vec<u8>> {
        let facts = self.facts(now, session, look);
        let ask = &now.ask;
        let (config, theme) = (session.config(), session.theme());
        let canvas = Canvas {
            columns: ask.columns,
            indent: ask.indent,
            pictures: ask.pictures,
            logo: here().logo,
            english: ask.english,
            sample: false,
        };
        let mut drawn = draw(&facts, &config, &theme, &canvas);
        let taken = drawn.at() + 2 + canvas.indent;
        few(&mut drawn.right, canvas.columns.saturating_sub(taken));
        let wide = session.shell().multibyte;
        let mut fields = fields(&drawn, &theme, wide);
        let of = (facts.root, ask.pictures);
        let same = |f: &&Fixed| {
            Arc::ptr_eq(&f.config, &config) && Arc::ptr_eq(&f.theme, &theme) && f.of == of
        };
        let fixed = match now.fixed.as_ref().filter(same) {
            Some(fixed) => fixed.fields.clone(),
            None => {
                let fields = fixed(&facts, &config, &theme, &canvas, session);
                now.fixed = Some(Fixed {
                    config: config.clone(),
                    theme: theme.clone(),
                    of,
                    fields: fields.clone(),
                });
                fields
            }
        };
        let known = if ask.knows { 5 } else { 3 };
        fields.splice(4..4, fixed.into_iter().take(known));
        let whole = match config.prompt.keep {
            Keep::None => false,
            Keep::Moved => now.moved,
            Keep::All => true,
        };
        if whole && ask.knows {
            fields[2].clear();
        }
        if known == 5 && ask.vars.contains_key("packed") {
            if fields.len() > 9 {
                let right = fields.split_off(9).join("\0");
                fields.push(right);
            }
            // With every piece on it is most of the answer, and always the same.
            let sign = sign(&fields[7]);
            fields[7] = if ask.vars.get("wants") == Some(&sign) {
                "=".to_owned()
            } else {
                format!("={sign} {}", fields[7])
            };
        }
        fields.into_iter().map(String::into_bytes).collect()
    }
}

/// Leaves the steps of a right side that the shell can use, which has to take
/// each one out of the answer: with every piece on they were forty, and more
/// than all the rest. The shell shows the first one that fits, so one that does
/// not fit beside an empty line, or as wide as the one before, is never seen;
/// and when there are many, two that are nearly as wide are as good as one.
fn few(steps: &mut Vec<Text>, room: usize) {
    const MANY: usize = 12;
    steps.retain(|step| step.width() <= room);
    let widest = steps.first().map_or(0, Text::width);
    let apart = if steps.len() > MANY {
        widest.div_ceil(MANY)
    } else {
        1
    };
    let (mut last, mut left) = (usize::MAX, steps.len());
    steps.retain(|step| {
        left -= 1;
        // The least of all stays: it is for when there is hardly any room.
        let kept = left == 0 || last - step.width() >= apart;
        if kept {
            last = step.width();
        }
        kept
    });
}

/// The fields 4 to 8 of an answer.
fn fixed(
    facts: &Facts,
    config: &Config,
    theme: &Theme,
    canvas: &Canvas,
    session: &Session,
) -> [String; 5] {
    let shell = session.shell();
    let rest = rest(facts, config, theme, canvas);
    let [good, bad] = &rest.mark;
    let [then, else_] = &rest.arrow;
    let mut rest = [good, bad, &rest.dir, then, else_, &rest.result]
        .map(|text| text.zsh(theme, shell.multibyte));
    // The folder, which zsh writes by itself.
    rest[2] = rest[2].replace('~', "%~");
    [
        u8::from(config.prompt.spacing).to_string(),
        cursor(theme),
        rest.join("\n"),
        wants(&config.prompt),
        waits(&config.prompt, &shell.aliases),
    ]
}

/// The answer, and with it all that zsh needs until Enter:
///
/// - 0: what is before the command.
/// - 1: the column where the command starts.
/// - 2: what it shrinks to. Nothing: it stays as it is.
/// - 3: the line under the command, or nothing.
/// - 4: `1` with an empty line before it.
/// - 5: the color of the cursor, or nothing.
/// - 6: what zsh draws when nobody answers, in six lines: the mark after
///   something that went well and something that did not, the folder, `❯` in
///   the same two ways, and the code of what did not, with `@` for it.
/// - 7: the variables whose value has to come with the next request. With
///   `packed=1`, `=`, their sign, a blank and them; or only `=` when the
///   request had that sign in `wants`.
/// - 8: the commands some piece waits for, with a `|` between them.
/// - 9 on, in pairs: the right side from all of it to the least, its width
///   and it. With `packed=1` in the request, all of it in the 9, with a NUL
///   between.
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

/// What tells a list of names from another.
fn sign(names: &str) -> String {
    let mut hasher = std::hash::DefaultHasher::new();
    names.hash(&mut hasher);
    format!("{:x}", hasher.finish())
}

/// The variables the wanted pieces read.
fn wants(config: &Prompt) -> String {
    let mut names: Vec<&str> = Vec::new();
    for piece in &config.wanted() {
        names.extend(vars(config, *piece));
    }
    names.sort_unstable();
    names.dedup();
    names.join(" ")
}

/// The commands some piece waits for, and the aliases that run them. Only the
/// names that mean nothing to a pattern of zsh.
fn waits(config: &Prompt, aliases: &HashMap<String, String>) -> String {
    let mut names: BTreeSet<&str> = BTreeSet::new();
    for piece in &config.wanted() {
        names.extend(with(config, *piece));
    }
    if names.is_empty() {
        return String::new();
    }
    let short: Vec<&str> = aliases
        .keys()
        .map(String::as_str)
        .filter(|alias| names.contains(runs(alias, aliases)))
        .collect();
    names.extend(short);
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.+".contains(c);
    let names: Vec<&str> = names
        .into_iter()
        .filter(|name| !name.is_empty() && name.chars().all(plain))
        .collect();
    names.join("|")
}

/// The command a word runs: itself, or the one an alias starts with.
fn runs<'a>(word: &'a str, aliases: &'a HashMap<String, String>) -> &'a str {
    let first = |text: &'a str| text.split_whitespace().next();
    match aliases.get(word).and_then(|text| first(text)) {
        Some(command) if command != word => command,
        _ => word,
    }
}

/// Whether a folder is in `~/work`, or has a `Cargo.toml` in it or over it.
fn near(place: &str, cwd: &Path, home: &Path, disk: &nosh_core::disk::Disk) -> bool {
    if let Some(rest) = place.strip_prefix('~') {
        return cwd.starts_with(home.join(rest.trim_start_matches('/')));
    }
    if place.starts_with('/') {
        return cwd.starts_with(place);
    }
    !disk.slow(cwd) && cwd.ancestors().any(|folder| folder.join(place).exists())
}

fn cursor(theme: &Theme) -> String {
    match theme.palette.color(Token::Accent) {
        Color::Rgb(rgb) if theme.depth == Depth::True => rgb.to_string(),
        _ => String::new(),
    }
}

/// What does not change while the daemon lives.
struct Host {
    container: Option<String>,
    logo: char,
}

/// Whether this is a container.
pub fn boxed() -> bool {
    let signs = ["/.dockerenv", "/run/.containerenv"];
    signs.iter().any(|f| Path::new(f).exists())
}

fn here() -> &'static Host {
    static HERE: OnceLock<Host> = OnceLock::new();
    HERE.get_or_init(|| {
        let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        let id = distribution(&release);
        let boxed = boxed();
        let host = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
        Host {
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
    fn what_the_shell_is_asked_for() {
        let mut config = Prompt::default();
        assert_eq!(wants(&config), "");
        config.pieces.push(Piece::Python);
        assert!(wants(&config).split(' ').any(|v| v == "VIRTUAL_ENV"));
        config.pieces.push(Piece::Text);
        let own = config.own.entry(Piece::Text).or_default();
        own.set("var", Some("CLIENT"));
        assert!(wants(&config).split(' ').any(|v| v == "CLIENT"));
        // Its value would go out of the shell.
        let own = config.own.entry(Piece::Text).or_default();
        own.set("var", Some("API_TOKEN"));
        assert!(!wants(&config).contains("API_TOKEN"));
        let alias = |name: &str, text: &str| (name.to_owned(), text.to_owned());
        let aliases = HashMap::from([
            alias("k", "kubectl --context lab"),
            alias("kubectl", "kubectl"),
            alias("l", "ls"),
            alias("k(e)", "kubectl"),
        ]);
        assert_eq!(waits(&config, &aliases), "");
        let own = config.own.entry(Piece::Python).or_default();
        own.set("with", Some("kubectl,helm,a*b"));
        assert_eq!(waits(&config, &aliases), "helm|k|kubectl");
        assert_eq!(runs("k", &aliases), "kubectl");
        assert_eq!(runs("helm", &aliases), "helm");
    }

    #[test]
    fn a_right_side_in_few_steps() {
        let trim = |widths: &[usize], room| {
            let step = |w: &usize| Text::of(&"x".repeat(*w), crate::draw::MINE);
            let mut steps: Vec<Text> = widths.iter().map(step).collect();
            few(&mut steps, room);
            steps.iter().map(Text::width).collect::<Vec<_>>()
        };
        assert_eq!(trim(&[], 50), [0; 0]);
        // What does not fit, and what is as wide as another.
        assert_eq!(trim(&[70, 50, 50, 49, 8], 50), [50, 49, 8]);
        // Many: from the widest that fits to the least, and no more than that.
        let many: Vec<usize> = (3..200).rev().collect();
        let left = trim(&many, 140);
        assert_eq!((left[0], left[left.len() - 1]), (140, 3));
        assert!(left.len() <= 13, "{left:?}");
        assert!(left.windows(2).all(|two| two[0] - two[1] <= 12), "{left:?}");
    }

    #[test]
    fn near_a_folder_or_a_file() {
        let disk = nosh_core::disk::Disk::default();
        let home = Path::new("/home/x");
        let is = |place, cwd| near(place, Path::new(cwd), home, &disk);
        assert!(is("~/work", "/home/x/work/app"));
        assert!(!is("~/work", "/home/x/workshop"));
        assert!(is("/etc", "/etc/zsh"));
        assert!(is("Cargo.toml", env!("CARGO_MANIFEST_DIR")));
        assert!(!is("Cargo.toml", "/etc"));
    }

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
