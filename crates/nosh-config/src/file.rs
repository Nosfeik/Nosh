//! The file on disk: read, kept in force, rewritten without losing anything.

use crate::{Accent, Config, Mode};
use std::collections::BTreeMap;
use std::fmt;
use std::io::{self, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::{Arc, PoisonError, RwLock};
use std::time::SystemTime;
use toml_edit::{Document, DocumentMut};

/// `$XDG_CONFIG_HOME/nosh/config.toml`, or `~/.config/nosh/config.toml`.
pub fn path() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    set("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(PathBuf::from(set("HOME")?).join(".config")))
        .map(|config| config.join("nosh/config.toml"))
}

/// Something in the file nosh could not use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Problem {
    /// `styles.ip`; empty when the file cannot be read at all.
    pub key: String,
    pub reason: String,
    /// Byte in the file; [`File::problems`] turns it into a line.
    at: Option<usize>,
    pub line: Option<usize>,
}

impl Problem {
    pub(crate) fn new(key: &str, reason: &str, span: Option<Range<usize>>) -> Self {
        Self {
            key: key.to_owned(),
            reason: reason.to_owned(),
            at: span.map(|s| s.start),
            line: None,
        }
    }

    fn placed(mut self, text: &str) -> Self {
        self.line = self
            .at
            .and_then(|at| text.get(..at))
            .map(|before| before.matches('\n').count() + 1);
        self
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(line) = self.line {
            write!(f, "{line}: ")?;
        }
        if !self.key.is_empty() {
            write!(f, "{}: ", self.key)?;
        }
        f.write_str(&self.reason)
    }
}

/// Reads the text of a file over what was in force. `Err` when it is not
/// TOML, and then nothing changes.
fn read(text: &str, last: &Config) -> Result<(Config, Vec<Problem>), Problem> {
    let document = Document::parse(text).map_err(|error| {
        let reason = error.message().lines().next().unwrap_or("TOML inválido");
        Problem::new("", reason, error.span()).placed(text)
    })?;
    let mut problems = Vec::new();
    let config = Config::read(document.as_table(), last, &mut problems);
    let problems = problems.into_iter().map(|p| p.placed(text)).collect();
    Ok((config, problems))
}

/// The file, to be edited by the configurator or the wizard.
pub struct File {
    path: PathBuf,
    pub(crate) document: DocumentMut,
    pub(crate) config: Config,
    problems: Vec<Problem>,
}

impl File {
    /// Opens the file; one that does not exist is an empty one. A file that
    /// is not TOML is not opened: saving would destroy it.
    pub fn open(path: &Path) -> Result<Self, Problem> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
            Err(e) => return Err(Problem::new("", &e.to_string(), None)),
        };
        Self::of(path, &text)
    }

    /// The file as if this was its text. Nothing is written until it is saved.
    pub fn of(path: &Path, text: &str) -> Result<Self, Problem> {
        let (config, problems) = read(text, &Config::default())?;
        let document = text
            .parse::<DocumentMut>()
            .map_err(|e| Problem::new("", e.message(), e.span()).placed(text))?;
        Ok(Self {
            path: path.to_owned(),
            document,
            config,
            problems,
        })
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    pub fn problems(&self) -> &[Problem] {
        &self.problems
    }

    /// Something of the file that only who uses it can tell is wrong: the key,
    /// by its tables, and why.
    pub fn problem(&self, key: &[&str], reason: &str) -> Problem {
        let text = self.text();
        // The one that is edited does not know where each thing is.
        let document = Document::parse(text.as_str()).ok();
        let span = document.as_ref().and_then(|document| {
            let mut item = document.as_item();
            for name in key {
                item = item.get(name)?;
            }
            item.span()
        });
        Problem::new(&key.join("."), reason, span).placed(&text)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Changes values. Only the keys that change are touched in the file.
    pub fn update(&mut self, change: impl FnOnce(&mut Config)) {
        let before = self.config.clone();
        change(&mut self.config);
        self.config.write(&before, self.document.as_table_mut());
    }

    /// Takes a key out by its name, `mark` or `piece.vpn.side`, so that it is
    /// nosh's own again. `false` when it was not there.
    pub fn unset(&mut self, key: &str) -> bool {
        fn out(table: &mut dyn toml_edit::TableLike, key: &str) -> bool {
            if table.remove(key).is_some() {
                return true;
            }
            // The rest of the name can have dots of its own.
            key.match_indices('.').any(|(at, _)| {
                let inner = table
                    .get_mut(&key[..at])
                    .and_then(|i| i.as_table_like_mut());
                inner.is_some_and(|inner| out(inner, &key[at + 1..]))
            })
        }
        if !out(self.document.as_table_mut(), key) {
            return false;
        }
        if let Ok(new) = Self::of(&self.path, &self.text()) {
            *self = new;
        }
        true
    }

    pub fn text(&self) -> String {
        self.document.to_string()
    }

    /// Writes it whole or not at all. When the file is a link (a dotfiles
    /// repository), what changes is the file it points to.
    pub fn save(&self) -> io::Result<()> {
        let target = std::fs::canonicalize(&self.path).unwrap_or_else(|_| self.path.clone());
        let Some(dir) = target.parent() else {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        };
        std::fs::create_dir_all(dir)?;
        let draft = dir.join(format!(".config.toml.{}", std::process::id()));
        let written = std::fs::File::create(&draft).and_then(|mut file| {
            file.write_all(self.text().as_bytes())?;
            file.sync_all()?;
            if let Ok(meta) = std::fs::metadata(&target) {
                file.set_permissions(meta.permissions())?;
            }
            std::fs::rename(&draft, &target)
        });
        if written.is_err() {
            let _ = std::fs::remove_file(&draft);
        }
        written
    }
}

/// The settings in force in the daemon.
pub struct Store {
    path: Option<PathBuf>,
    /// nosbar's own settings, to follow its dark and light when nobody asks
    /// for one. It does not have to be there.
    nosbar: Option<PathBuf>,
    state: RwLock<State>,
}

#[derive(Clone, Default)]
struct State {
    config: Arc<Config>,
    problems: Vec<Problem>,
    generation: u64,
    seen: [Mark; 2],
    bar: Bar,
}

/// What nosbar's settings say of its look.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Bar {
    theme: Option<Mode>,
    /// Only when it is one of its hues: the one it takes from the wallpaper is
    /// not written anywhere.
    accent: Option<Accent>,
}

/// The date and size of a file; `None` when there is none.
type Mark = Option<(SystemTime, u64)>;

fn mark(path: Option<&Path>) -> Mark {
    let meta = std::fs::metadata(path?).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

fn bar(path: Option<&Path>) -> Bar {
    let text = path.and_then(|p| std::fs::read_to_string(p).ok());
    let Some(document) = text.and_then(|t| Document::parse(t).ok()) else {
        return Bar::default();
    };
    let value = |table: &str, key: &str| document.get(table)?.get(key)?.as_str();
    Bar {
        theme: value("bar", "theme").and_then(|t| Mode::setting(t).flatten()),
        accent: value("notch", "accent")
            .and_then(Accent::parse)
            .filter(|a| matches!(a, Accent::Named(_) | Accent::Color(_))),
    }
}

impl Store {
    pub fn new(path: Option<PathBuf>) -> Self {
        let nosbar = path
            .as_ref()
            .and_then(|p| Some(p.parent()?.parent()?.join("nosbar/settings.toml")));
        let store = Self {
            path,
            nosbar,
            state: RwLock::default(),
        };
        store.reload();
        store
    }

    pub fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// The files whose changes matter.
    pub fn watched(&self) -> impl Iterator<Item = &Path> {
        self.path.iter().chain(&self.nosbar).map(PathBuf::as_path)
    }

    /// The theme of a terminal nobody has asked about (its background is not
    /// known): nosbar's, else dark.
    pub fn system_mode(&self) -> Mode {
        self.with(|s| s.bar.theme.unwrap_or(Mode::Dark))
    }

    pub fn config(&self) -> Arc<Config> {
        self.with(|s| s.config.clone())
    }

    /// The settings of a shell: these, its variables over them, and nosbar's
    /// accent where it is the one wanted.
    pub fn config_for(&self, variables: &BTreeMap<String, String>) -> Config {
        let (mut config, bar) = self.with(|s| (s.config.with(variables), s.bar.accent));
        if let (Accent::Nosbar, Some(accent)) = (config.look.accent, bar)
            && !config.look.scheme().says(crate::Token::Accent)
        {
            config.look.accent = accent;
        }
        config
    }

    /// Raised each time a value changes.
    pub fn generation(&self) -> u64 {
        self.with(|s| s.generation)
    }

    /// Why some of the file, or all of it, is not in force.
    pub fn problems(&self) -> Vec<Problem> {
        self.with(|s| s.problems.clone())
    }

    /// Whether a file is another than the one read last. Two `stat`.
    pub fn stale(&self) -> bool {
        self.marks() != self.with(|s| s.seen)
    }

    /// Reads the file again; `true` when something changed. A file that
    /// cannot be read changes nothing: the last good values stay.
    pub fn reload(&self) -> bool {
        let seen = self.marks();
        let bar = bar(self.nosbar.as_deref());
        let text = match &self.path {
            Some(path) => match std::fs::read_to_string(path) {
                Ok(text) => Ok(text),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
                Err(e) => Err(Problem::new("", &e.to_string(), None)),
            },
            None => Ok(String::new()),
        };
        let last = self.config();
        let result = text.and_then(|text| read(&text, &last));
        let mut state = self.state.write().unwrap_or_else(PoisonError::into_inner);
        state.seen = seen;
        let mut changed = state.bar != bar;
        state.bar = bar;
        match result {
            Ok((config, problems)) => {
                state.problems = problems;
                if *state.config != config {
                    state.config = Arc::new(config);
                    changed = true;
                }
            }
            Err(problem) => state.problems = vec![problem],
        }
        if changed {
            state.generation += 1;
        }
        changed
    }

    fn marks(&self) -> [Mark; 2] {
        [mark(self.path.as_deref()), mark(self.nosbar.as_deref())]
    }

    fn with<T>(&self, look: impl FnOnce(&State) -> T) -> T {
        look(&self.state.read().unwrap_or_else(PoisonError::into_inner))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Rgb;
    use crate::section::{Commands, Layout, Mark, Piece};

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nosh-config-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    const TEXT: &str = "\
# mine
theme = \"light\" # by day
future = 3
pieces = [\"dir\", \"git\"]

[styles]
ip = \"accent bold\"
url.path = \"mine\"
\"hash.md5\" = \"error\"

[somebody.else]
x = [1, 2]
";

    #[test]
    fn the_file_is_read() {
        let (config, problems) = read(TEXT, &Config::default()).unwrap();
        assert_eq!(problems, []);
        assert_eq!(config.look.theme, Some(Mode::Light));
        assert_eq!(config.prompt.pieces, [Piece::Dir, Piece::Git]);
        assert_eq!(config.prompt.slow, 10);
        assert_eq!(config.line.styles["ip"], "accent bold");
        assert_eq!(config.line.styles["url.path"], "mine");
        assert_eq!(config.line.styles["hash.md5"], "error");
        assert_eq!(read("", &config).unwrap().0, Config::default());
    }

    #[test]
    fn saving_keeps_what_is_not_ours() {
        let dir = folder("save");
        let real = dir.join("real.toml");
        let path = dir.join("config.toml");
        std::fs::write(&real, TEXT).unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        let mut file = File::open(&path).unwrap();
        file.update(|c| {
            c.look.theme = Some(Mode::Dark);
            c.look.accent = Accent::Color(Rgb::from(0x60a5fa));
            c.prompt.layout = Layout::Above;
            c.prompt.pieces = vec![Piece::Target, Piece::Dir];
            c.prompt.spacing = false;
            c.line.commands = Commands::Marked;
            c.line.styles.insert("ip".to_owned(), "mine".to_owned());
            c.line
                .styles
                .insert("url.path".to_owned(), "dim".to_owned());
            c.line.styles.remove("hash.md5");
        });
        file.save().unwrap();
        let text = std::fs::read_to_string(&real).unwrap();
        for kept in ["# mine", "future = 3", "[somebody.else]", "x = [1, 2]"] {
            assert!(text.contains(kept), "{kept} is gone:\n{text}");
        }
        for new in [
            "theme = \"dark\" # by day",
            "accent = \"#60a5fa\"",
            "layout = \"above\"",
            "pieces = [\"target\", \"dir\"]",
            "spacing = false",
            "commands = \"marked\"",
            "ip = \"mine\"",
        ] {
            assert!(text.contains(new), "{new} is not there:\n{text}");
        }
        for not in ["hash.md5", "mark", "slow"] {
            assert!(
                !text.contains(&format!("{not} =")),
                "{not} is there:\n{text}"
            );
        }
        assert!(std::fs::symlink_metadata(&path).unwrap().is_symlink());
        assert_eq!(&File::open(&path).unwrap().config, file.config(), "{text}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_variables_of_a_shell_win() {
        let (config, _) = read(TEXT, &Config::default()).unwrap();
        let variables = [
            ("theme", "dark"),
            ("pieces", "dir,vpn target"),
            ("slow", "3"),
            ("spacing", "0"),
            ("mark", "nonsense"),
            ("styles.ip", "error"),
        ];
        let variables = variables.map(|(k, v)| (k.to_owned(), v.to_owned())).into();
        let mine = config.with(&variables);
        assert_eq!(mine.look.theme, Some(Mode::Dark));
        assert_eq!(mine.prompt.pieces, [Piece::Dir, Piece::Vpn, Piece::Target]);
        assert_eq!((mine.prompt.slow, mine.prompt.spacing), (3, false));
        assert_eq!(mine.prompt.mark, Mark::Ghost);
        assert_eq!(mine.line.styles["ip"], "error");
        assert_eq!(mine.line.styles["url.path"], "mine");
        assert_eq!(config.with(&BTreeMap::new()), config);
    }

    #[test]
    fn a_broken_file_changes_nothing() {
        let dir = folder("broken");
        let path = dir.join("nosh/config.toml");
        std::fs::create_dir_all(dir.join("nosh")).unwrap();
        std::fs::write(&path, TEXT).unwrap();
        let store = Store::new(Some(path.clone()));
        let good = store.config();
        assert_eq!(good.look.theme, Some(Mode::Light));

        std::fs::write(&path, "[look\ntheme = \"dark\"").unwrap();
        assert!(store.stale());
        assert!(!store.reload());
        assert!(!store.stale());
        assert_eq!(store.config(), good);
        assert_eq!(store.problems()[0].line, Some(1));
        assert!(File::open(&path).is_err());

        // A bad value: that one stays as it was, the others come in.
        let text = "theme = \"purple\"\naccent = \"#fff\"\n\n[styles]\nip = \"blod\"\nport = 3\n";
        std::fs::write(&path, text).unwrap();
        assert!(store.reload());
        let now = store.config();
        assert_eq!(now.look.theme, Some(Mode::Light));
        assert_eq!(now.look.accent, Accent::Color(Rgb::from(0xffffff)));
        assert_eq!(now.line.styles["ip"], "accent bold");
        assert!(!now.line.styles.contains_key("port"));
        let said: Vec<String> = store.problems().iter().map(ToString::to_string).collect();
        assert_eq!(
            said,
            [
                "1: theme: valor inválido",
                "5: styles.ip: valor inválido",
                "6: styles.port: valor inválido"
            ]
        );
        std::fs::remove_file(&path).unwrap();
        assert!(store.reload());
        assert_eq!(*store.config(), Config::default());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn nosbar_is_followed() {
        let dir = folder("bar");
        let store = Store::new(Some(dir.join("nosh/config.toml")));
        let none = BTreeMap::new();
        assert_eq!(store.system_mode(), Mode::Dark);
        assert_eq!(store.config_for(&none).look.accent, Accent::Nosbar);
        std::fs::create_dir_all(dir.join("nosbar")).unwrap();
        let settings = "[bar]\ntheme = \"light\"\n[notch]\naccent = \"teal\"\n";
        std::fs::write(dir.join("nosbar/settings.toml"), settings).unwrap();
        assert!(store.stale() && store.reload());
        assert_eq!(store.system_mode(), Mode::Light);
        assert_eq!(store.config_for(&none).look.accent, Accent::Named("teal"));
        let blue = [("accent".to_owned(), "blue".to_owned())].into();
        assert_eq!(store.config_for(&blue).look.accent, Accent::Named("blue"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
