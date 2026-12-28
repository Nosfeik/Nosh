//! What the daemon does for the tools: it writes their files in nosh's cache
//! and tells the shell where they are and what goes with them.
//!
//! Each look has a folder of its own, named by what is in it. So two
//! terminals, one dark and one light, do not take the files from each other,
//! nothing is written twice, and a shell never reads half of a file.

use crate::wear::Wear;
use crate::{bat, lsd};
use nosh_config::{Config, Depth};
use nosh_core::{Call, Reply, Service};
use std::collections::HashSet;
use std::io;
use std::os::unix::fs::{MetadataExt, symlink};
use std::os::unix::process::CommandExt;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime};

/// The looks kept of each tool.
const KEPT: usize = 8;
/// `bat cache --build` takes two thirds of a second.
const PATIENCE: Duration = Duration::from_secs(30);

#[derive(Default)]
pub struct ToolsService {
    /// One at a time, and the ones that could not be made.
    failed: Mutex<HashSet<PathBuf>>,
}

/// What a shell says of itself: where its things are, and what it has.
struct Asked {
    home: PathBuf,
    /// `~/.config` and `~/.cache`, or where this user has them.
    config: PathBuf,
    cache: PathBuf,
    lsd: Option<PathBuf>,
    bat: Option<PathBuf>,
    bat_settings: PathBuf,
}

impl Asked {
    fn new(call: &Call<'_>) -> Option<Self> {
        let path = |field| Some(PathBuf::from(call.text(field))).filter(|p| p.is_absolute());
        Some(Self {
            home: path(0)?,
            config: path(1)?,
            cache: path(2)?.join("nosh/tools"),
            lsd: path(3),
            bat: path(4),
            bat_settings: path(5).unwrap_or_default(),
        })
    }
}

impl Service for ToolsService {
    fn kinds(&self) -> &'static [&'static str] {
        &["tools"]
    }

    fn slow(&self, _kind: &str) -> bool {
        true
    }

    fn call(&self, call: Call<'_>) -> Reply {
        let Some(asked) = Asked::new(&call) else {
            return Reply::Error("tools: which home?".to_owned());
        };
        let config = call.session.config();
        let wear = Wear::of(&config, &call.session.theme());
        let mut answer = Answer::new(&config, &wear, &asked);
        if config.tools.lsd && asked.lsd.is_some() {
            answer.lsd = lsd_home(&config, &wear, &asked).unwrap_or_default();
        }
        if let Some(program) = asked.bat.as_ref().filter(|_| config.tools.bat) {
            answer.when = std::fs::metadata(program).map_or(0, |m| m.mtime());
            match Themes::new(&wear, &asked, program, answer.when) {
                themes if themes.ready() => answer.bat = themes.folder,
                themes => {
                    // The rest does not wait for it.
                    call.session.send("tools", call.id, &answer.fields());
                    // While one tries palettes, only the last one is made.
                    let late = || call.session.superseded("tools", call.id);
                    if !self.build(&themes, program, late) || late() {
                        return Reply::Later;
                    }
                    answer.bat = themes.folder;
                }
            }
            touch(&answer.bat);
        }
        touch(&answer.lsd);
        tidy(&asked.cache);
        Reply::Fields(
            answer
                .fields()
                .into_iter()
                .map(String::into_bytes)
                .collect(),
        )
    }
}

/// What the shell is told, in pairs. An empty folder is a tool that is left
/// as it was.
#[derive(Default)]
struct Answer {
    ls_colors: String,
    lsd: PathBuf,
    bat: PathBuf,
    /// The date of the `bat` its themes were made for: another cannot read
    /// them.
    when: i64,
    options: String,
    millions: bool,
    aliases: String,
}

impl Answer {
    fn new(config: &Config, wear: &Wear, asked: &Asked) -> Self {
        let tools = &config.tools;
        let has = |program: &Option<PathBuf>| {
            let name = program.as_ref().and_then(|p| p.file_name());
            name.map(|n| n.to_string_lossy().into_owned())
        };
        let (lsd, bat) = (has(&asked.lsd), has(&asked.bat));
        let alias = |name: &'static str| {
            let does = match name {
                "ls" => format!("{} --group-directories-first", lsd.as_ref()?),
                "ll" => format!("{} -l --group-directories-first", lsd.as_ref()?),
                "la" => format!("{} -A --group-directories-first", lsd.as_ref()?),
                "lt" => format!("{} --tree --depth 3", lsd.as_ref()?),
                _ => bat.clone()?,
            };
            Some(format!("{name}\0{does}"))
        };
        let yours = read(&asked.bat_settings);
        Self {
            ls_colors: match tools.ls_colors {
                true => wear.ls_colors(),
                false => String::new(),
            },
            options: bat::options(tools, &yours),
            millions: wear.depth() == Depth::True,
            aliases: tools
                .wanted()
                .filter_map(alias)
                .collect::<Vec<_>>()
                .join("\0"),
            ..Self::default()
        }
    }

    fn fields(&self) -> Vec<String> {
        let path = |path: &Path| path.to_string_lossy().into_owned();
        [
            ("ls-colors", self.ls_colors.clone()),
            ("lsd", path(&self.lsd)),
            ("bat", path(&self.bat)),
            ("bat-when", self.when.to_string()),
            ("bat-options", self.options.clone()),
            ("millions", u8::from(self.millions).to_string()),
            ("aliases", self.aliases.clone()),
        ]
        .into_iter()
        .flat_map(|(key, value)| [key.to_owned(), value])
        .collect()
    }
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// A number for a text: FNV-1a, which is the same in every machine.
fn mark(parts: &[&str]) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in parts.iter().flat_map(|p| p.bytes().chain([0])) {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Makes a folder whole or not at all: `fill` puts its files in a draft.
fn make(folder: &Path, fill: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<()> {
    if folder.is_dir() {
        return Ok(());
    }
    let draft = folder.with_extension(format!("{}.draft", std::process::id()));
    let _ = std::fs::remove_dir_all(&draft);
    std::fs::create_dir_all(&draft)?;
    let done = fill(&draft).and_then(|()| std::fs::rename(&draft, folder));
    if done.is_err() {
        let _ = std::fs::remove_dir_all(&draft);
    }
    // Another terminal made the same one a moment before.
    if folder.is_dir() { Ok(()) } else { done }
}

/// The home that `lsd` is given.
fn lsd_home(config: &Config, wear: &Wear, asked: &Asked) -> io::Result<PathBuf> {
    let yours = ["yaml", "yml"].map(|end| asked.config.join("lsd/config").with_extension(end));
    let yours = yours.iter().find(|p| p.is_file()).map(|p| read(p));
    let files = [
        (
            "config.yaml",
            lsd::config(config, &yours.unwrap_or_default()),
        ),
        ("colors.yaml", lsd::colors(wear)),
        ("icons.yaml", lsd::icons(config)),
    ];
    let links = git_links(asked);
    let mut parts: Vec<&str> = files.iter().map(|f| f.1.as_str()).collect();
    let places: Vec<String> = links
        .iter()
        .map(|l| format!("{}\n{}", l.0.display(), l.1.display()))
        .collect();
    parts.extend(places.iter().map(String::as_str));
    let folder = asked.cache.join(format!("lsd-{}", mark(&parts)));
    make(&folder, |draft| {
        let dir = draft.join(".config/lsd");
        // Before 1.0 a theme is one of this folder, by its name.
        std::fs::create_dir_all(dir.join("themes"))?;
        for (name, text) in &files {
            std::fs::write(dir.join(name), text)?;
        }
        symlink("../colors.yaml", dir.join("themes/custom.yaml"))?;
        for (place, to) in &links {
            let place = draft.join(place);
            if let Some(dir) = place.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let _ = symlink(to, place);
        }
        Ok(())
    })?;
    Ok(folder)
}

/// What git reads of a home, for the column of `lsd` that says what changed:
/// your settings, and the files they name from the home.
fn git_links(asked: &Asked) -> Vec<(PathBuf, PathBuf)> {
    let settings = asked.home.join(".gitconfig");
    let mut links = vec![
        (PathBuf::from(".gitconfig"), settings.clone()),
        (PathBuf::from(".config/git"), asked.config.join("git")),
    ];
    for line in read(&settings).lines() {
        let Some((_, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"');
        let Some(name) = value.strip_prefix("~/").map(PathBuf::from) else {
            continue;
        };
        let inside = name.components().all(|c| matches!(c, Component::Normal(_)));
        if inside && !name.starts_with(".config") {
            links.push((name.clone(), asked.home.join(name)));
        }
    }
    links.retain(|l| l.1.exists());
    links.dedup();
    links
}

/// The cache of `bat` with nosh's theme.
struct Themes {
    folder: PathBuf,
    theme: String,
    /// The languages you added, which are in the same cache.
    languages: PathBuf,
}

impl Themes {
    fn new(wear: &Wear, asked: &Asked, program: &Path, when: i64) -> Self {
        let theme = bat::theme(wear);
        let languages = asked.bat_settings.with_file_name("syntaxes");
        let changed = std::fs::metadata(&languages).map_or(0, |m| m.mtime());
        let name = mark(&[
            &theme,
            &program.to_string_lossy(),
            &when.to_string(),
            &changed.to_string(),
        ]);
        Self {
            folder: asked.cache.join(format!("bat-{name}")),
            theme,
            languages,
        }
    }

    fn ready(&self) -> bool {
        self.folder.join("themes.bin").is_file()
    }

    fn build(&self, program: &Path) -> io::Result<()> {
        make(&self.folder, |draft| {
            let source = draft.join("source");
            std::fs::create_dir_all(source.join("themes"))?;
            let theme = source.join("themes").join(bat::NAME);
            std::fs::write(theme.with_extension("tmTheme"), &self.theme)?;
            if self.languages.is_dir() {
                symlink(&self.languages, source.join("syntaxes"))?;
            }
            let mut command = Command::new(program);
            command
                .args(["cache", "--build", "--source"])
                .arg(&source)
                .arg("--target")
                .arg(draft)
                .env_clear()
                .env("HOME", draft)
                .current_dir(draft)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            // SAFETY: one system call between fork and exec. Nobody waits for
            // this.
            unsafe {
                command.pre_exec(|| {
                    libc::nice(10);
                    Ok(())
                });
            }
            wait(&mut command)?;
            std::fs::metadata(draft.join("themes.bin")).map(|_| ())
        })
    }
}

fn wait(command: &mut Command) -> io::Result<()> {
    let mut child = command.spawn()?;
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return match status.success() {
                true => Ok(()),
                false => Err(io::Error::other("bat could not")),
            };
        }
        if started.elapsed() > PATIENCE {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::from(io::ErrorKind::TimedOut));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

impl ToolsService {
    /// Has `bat` make its cache, once for each look: what fails is not tried
    /// again.
    fn build(&self, themes: &Themes, program: &Path, late: impl Fn() -> bool) -> bool {
        let mut failed = self.failed.lock().unwrap_or_else(PoisonError::into_inner);
        if themes.ready() {
            return true;
        }
        if late() || failed.contains(&themes.folder) {
            return false;
        }
        let done = themes.build(program).is_ok();
        if !done {
            failed.insert(themes.folder.clone());
        }
        done
    }
}

/// Says that a folder is in use, for [`tidy`].
fn touch(folder: &Path) {
    if folder.as_os_str().is_empty() {
        return;
    }
    if let Ok(folder) = std::fs::File::open(folder) {
        let _ = folder.set_modified(SystemTime::now());
    }
}

/// Removes the looks that have not been worn for the longest. A shell that
/// still has one asks again.
fn tidy(cache: &Path) {
    let Ok(entries) = std::fs::read_dir(cache) else {
        return;
    };
    let mut all: Vec<(SystemTime, String, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let when = entry.metadata().ok()?.modified().ok()?;
            let name = entry.file_name().into_string().ok()?;
            Some((when, name, entry.path()))
        })
        .collect();
    all.sort_by_key(|entry| std::cmp::Reverse(entry.0));
    for tool in ["lsd-", "bat-"] {
        let mine = all.iter().filter(|entry| entry.1.starts_with(tool));
        for (_, _, path) in mine.skip(KEPT) {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nosh_config::Mode;

    struct Place(PathBuf);

    impl Place {
        fn new(name: &str) -> Self {
            let root = std::env::temp_dir().join(format!("nosh-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&root);
            std::fs::create_dir_all(root.join(".config/lsd")).unwrap();
            Self(root)
        }

        fn asked(&self) -> Asked {
            Asked {
                home: self.0.clone(),
                config: self.0.join(".config"),
                cache: self.0.join(".cache/nosh/tools"),
                lsd: Some("/usr/bin/lsd".into()),
                bat: Some("/usr/bin/batcat".into()),
                bat_settings: self.0.join(".config/bat/config"),
            }
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn wear() -> Wear {
        Wear::new(&Config::default(), Mode::Dark, Depth::True)
    }

    #[test]
    fn a_home_with_yours_in_it() {
        let place = Place::new("lsd-home");
        let write = |name: &str, text: &str| std::fs::write(place.0.join(name), text).unwrap();
        write(".config/lsd/config.yaml", "size: short\n");
        write(".gitignore_global", "*.log\n");
        write(
            ".gitconfig",
            "[core]\n\texcludesfile = ~/.gitignore_global\n\tx = ~/../out\n\ty = ~/gone\n",
        );
        let asked = place.asked();
        let config = Config::default();
        let folder = lsd_home(&config, &wear(), &asked).unwrap();
        let text = read(&folder.join(".config/lsd/config.yaml"));
        assert_eq!(text, "size: short\ncolor:\n  theme: custom\n");
        assert_eq!(read(&folder.join(".gitignore_global")), "*.log\n");
        assert!(folder.join(".gitconfig").exists());
        assert!(!folder.join("gone").is_symlink());
        // The same look is the same folder, and another one is another.
        assert_eq!(lsd_home(&config, &wear(), &asked).unwrap(), folder);
        write(".config/lsd/config.yaml", "size: bytes\n");
        assert_ne!(lsd_home(&config, &wear(), &asked).unwrap(), folder);
        assert_eq!(
            read(&place.0.join(".config/lsd/config.yaml")),
            "size: bytes\n"
        );
    }

    #[test]
    fn old_looks_go() {
        let place = Place::new("tidy");
        let cache = place.asked().cache;
        for at in 0..12_u64 {
            let folder = cache.join(format!("lsd-{at}"));
            std::fs::create_dir_all(&folder).unwrap();
            let when = SystemTime::UNIX_EPOCH + Duration::from_secs(1000 + at);
            std::fs::File::open(&folder)
                .unwrap()
                .set_modified(when)
                .unwrap();
        }
        std::fs::create_dir_all(cache.join("mine")).unwrap();
        touch(&cache.join("lsd-0"));
        tidy(&cache);
        assert!(cache.join("lsd-0").is_dir() && cache.join("lsd-11").is_dir());
        assert!(!cache.join("lsd-1").exists() && !cache.join("lsd-4").exists());
        assert!(cache.join("mine").is_dir());
        assert_eq!(std::fs::read_dir(&cache).unwrap().count(), KEPT + 1);
    }

    #[test]
    fn a_program_that_fails_leaves_nothing() {
        let place = Place::new("bat-fails");
        let asked = place.asked();
        let service = ToolsService::default();
        let themes = Themes::new(&wear(), &asked, Path::new("/bin/false"), 1);
        assert!(!service.build(&themes, Path::new("/bin/false"), || false));
        assert!(!themes.ready() && !themes.folder.exists());
        assert_eq!(std::fs::read_dir(&asked.cache).unwrap().count(), 0);
    }

    #[test]
    fn aliases_are_only_of_what_is_there() {
        let place = Place::new("aliases");
        let mut asked = place.asked();
        asked.lsd = None;
        let mut config = Config::default();
        let none = Answer::new(&config, &wear(), &asked);
        assert_eq!(none.aliases, "", "nobody has asked for them");
        config.tools.aliases.fill(true);
        let answer = Answer::new(&config, &wear(), &asked);
        assert_eq!(answer.aliases, "cat\0batcat");
        assert!(answer.options.is_empty() && answer.millions);
    }
}
