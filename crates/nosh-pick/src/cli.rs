//! `nosh pick` and `nosh locate`.

use crate::disk;
use crate::engine::Desk;
use crate::files::Files;
use crate::index::{Kept, build, skip::expand};
use crate::query::Query;
use crate::service::refresher;
use crate::simple;
use crate::source::{Item, Show, Source};
use crate::ui::{self, End, Options, Terms};
use crate::visits;
use crate::wordlists::{self, Counts, Wordlists};
use crate::words::now;
use nosh_config::section::{Config, pick::KEYS};
use nosh_config::{Depth, Mode, Store};
use nosh_core::runtime;
use nosh_daemon::Client;
use nosh_engage::Current;
use std::collections::BTreeMap;
use std::io::{self, IsTerminal, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

const USAGE: &str = "\
nosh pick [files|dirs|history|wordlists|targets|templates] [-q TEXT] [-p PURPOSE] [-1] [-0]
nosh locate [-d] [-n COUNT] [-0] WORD...
nosh locate --refresh|--status";

fn usage() -> ExitCode {
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

/// The settings with the variables of who calls over them.
struct Here {
    config: Config,
    system: Mode,
    variables: BTreeMap<String, String>,
}

impl Here {
    fn new() -> Self {
        let store = Store::new(nosh_config::path());
        // The ones that are not settings are of the plugin.
        const NOT: &[&str] = &[
            "bin",
            "background",
            "colors",
            "runtime-dir",
            "targets",
            "lang",
            "pick",
        ];
        let variables: BTreeMap<String, String> = std::env::vars()
            .filter_map(|(name, value)| {
                let key = name.strip_prefix("NOSH_")?.to_lowercase().replace('_', "-");
                (!NOT.contains(&key.as_str()) && !value.is_empty()).then_some((key, value))
            })
            .collect();
        Self {
            config: store.config_for(&variables),
            system: store.system_mode(),
            variables,
        }
    }
}

fn var(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

fn cwd(home: &Path) -> PathBuf {
    // `$PWD` keeps the links one came by.
    let said = PathBuf::from(std::env::var_os("PWD").unwrap_or_default());
    let real = std::env::current_dir().unwrap_or_else(|_| home.to_owned());
    let same = said.is_absolute()
        && std::fs::canonicalize(&said).ok() == std::fs::canonicalize(&real).ok();
    if same { said } else { real }
}

pub fn main(args: &[String]) -> ExitCode {
    match args.split_first() {
        Some((command, rest)) if command == "locate" => locate(rest),
        Some((_, rest)) => pick(rest),
        None => usage(),
    }
}

/// `nosh pick`
fn pick(args: &[String]) -> ExitCode {
    let mut what = None;
    let (mut typed, mut purpose, mut tool) = (String::new(), None, None);
    let (mut many, mut nul, mut widget) = (true, false, false);
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-q" => typed = args.next().cloned().unwrap_or_default(),
            "-p" => purpose = args.next().cloned().filter(|p| !p.is_empty()),
            "-t" => tool = args.next().cloned(),
            "-1" => many = false,
            "-0" => nul = true,
            "--widget" => widget = true,
            name if what.is_none() && KEYS.iter().any(|k| k.0 == name) => what = Some(name),
            _ => return usage(),
        }
    }
    let piped = !io::stdin().is_terminal();
    let what = match what {
        Some(what) => what,
        None if piped => "",
        None => "files",
    };
    if what == "history" && !piped {
        eprintln!("fc -rl -t '%s' 1 | nosh pick history");
        return ExitCode::from(2);
    }

    let here = Here::new();
    let home = disk::home();
    let cwd = cwd(&home);
    if widget {
        typed = looked_for(&typed, what, &home, &cwd);
    }
    let desk = Arc::new(Desk::default());
    let mut counts = Arc::new(Counts::default());
    let mut lists = None;
    let source: Arc<dyn Source> = match what {
        "files" | "dirs" => {
            let visited = (what == "dirs").then(|| visits::read(&visits::folders(&home), now()));
            let kept = Kept::new(&home, &here.config.pick);
            let files = Arc::new(Files::new(kept, &home, &cwd, visited));
            let kept = Kept::new(&home, &here.config.pick);
            follow(&files, kept, &desk);
            files
        }
        "wordlists" => {
            let found = Arc::new(Wordlists::new(
                &home,
                &here.config.pick.wordlists,
                purpose.as_deref(),
            ));
            wordlists::start(&found, &desk);
            counts = found.counts.clone();
            lists = Some(found.clone());
            found
        }
        "history" => {
            let folders = simple::Folders::default();
            learn(&folders, &desk, &here.config);
            Arc::new(simple::history(
                io::stdin(),
                &desk,
                folders,
                &home.to_string_lossy(),
            ))
        }
        "targets" => {
            let (mut all, mut now) = (var("NOSH_TARGETS"), var("TARGET"));
            if all.is_empty() && !widget {
                // Not from a shell of ours: what the files say.
                let current = Current::read(&here.config.engage);
                all = current.targets.join("\n");
                now = current.vars.get("TARGET").cloned().unwrap_or(now);
            }
            Arc::new(simple::targets(&all, &now, &desk))
        }
        "templates" => Arc::new(simple::templates_of(&desk, tool)),
        _ => Arc::new(simple::lines(
            io::stdin(),
            &desk,
            if nul { 0 } else { b'\n' },
        )),
    };
    let term = var("TERM");
    let options = Options {
        editing: widget,
        typed,
        many: many && !matches!(what, "history" | "dirs" | "templates"),
        preview: match what {
            "" | "targets" => 0,
            // Words are short, and their paths long.
            "wordlists" => 32,
            _ => 45,
        },
        terms: Terms {
            look: here.config.look.clone(),
            mode: Mode::of_background(&var("NOSH_BACKGROUND")),
            system: Some(here.system),
            depth: match var("NOSH_COLORS").as_str() {
                "" if var("COLORTERM").contains("24bit") || var("COLORTERM") == "truecolor" => {
                    Depth::True
                }
                "" if term.contains("256color") => Depth::Ansi256,
                "" if matches!(term.as_str(), "linux" | "vt100" | "dumb") => Depth::Ansi8,
                "" => Depth::True,
                said => Depth::parse(said),
            },
            variables: here.variables.clone(),
        },
        plain: matches!(term.as_str(), "linux" | "vt100" | "dumb"),
        counts: counts.clone(),
    };
    let end = match ui::run(source, &desk, options) {
        Ok(end) => end,
        Err(error) => {
            eprintln!("nosh: {error}");
            return ExitCode::from(3);
        }
    };
    if lists.is_some() {
        counts.save(&home);
    }
    let End::Chosen {
        items,
        folder,
        rest,
    } = end
    else {
        return ExitCode::from(130);
    };
    if lists.is_some() {
        let paths: Vec<PathBuf> = items.iter().map(|i| path_of(&i.value)).collect();
        let _ = visits::add(&visits::wordlists(&home), &paths, now());
    }
    let mut out = Vec::new();
    if widget {
        out.extend_from_slice(if folder { b"folder" } else { b"enter" });
        out.push(0);
        out.extend_from_slice(&rest);
        out.push(0);
        for item in &items {
            let value = if folder {
                place_of(item, &cwd)
            } else {
                item.value.clone()
            };
            out.extend_from_slice(&value);
            out.push(0);
        }
    } else {
        for item in &items {
            match (&item.show, what) {
                // Their value is only for the widget.
                (Show::Command(_, line), _) => out.extend_from_slice(line.as_bytes()),
                (Show::Template(at), _) => {
                    let line = nosh_spec::templates().get(*at).map_or("", |t| t.line);
                    out.extend_from_slice(line.as_bytes());
                }
                _ if folder => out.extend_from_slice(&place_of(item, &cwd)),
                _ => out.extend_from_slice(&item.value),
            }
            out.push(if nul { 0 } else { b'\n' });
        }
    }
    match io::stdout().write_all(&out) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::from(3),
    }
}

/// What to look for when that was under the cursor.
fn looked_for(typed: &str, what: &str, home: &Path, cwd: &Path) -> String {
    match what {
        // Another list instead of the one that is there, or the name of one
        // that is half written.
        "wordlists" => {
            if cwd.join(expand(home, typed)).is_file() {
                return String::new();
            }
            typed.rsplit('/').next().unwrap_or_default().to_owned()
        }
        // From here, which the index does not know about.
        "files" if typed.starts_with("../") => {
            let (mut folder, mut rest) = (cwd, typed);
            while let Some(after) = rest.strip_prefix("../") {
                (folder, rest) = (folder.parent().unwrap_or(folder), after);
            }
            format!("{}/{rest}", folder.to_string_lossy().trim_end_matches('/'))
        }
        "files" => typed.strip_prefix("./").unwrap_or(typed).to_owned(),
        _ => typed.to_owned(),
    }
}

fn path_of(value: &[u8]) -> PathBuf {
    std::ffi::OsString::from_vec(value.to_vec()).into()
}

/// The folder an item is, or the one it is in.
fn place_of(item: &Item, cwd: &Path) -> Vec<u8> {
    match &item.show {
        Show::Path(path) | Show::Wordlist(path, _) => {
            let path = cwd.join(path);
            let folder = if path.is_dir() {
                path.as_path()
            } else {
                path.parent().unwrap_or(cwd)
            };
            folder.as_os_str().as_bytes().to_vec()
        }
        _ => item.value.clone(),
    }
}

/// Fills a picker of files: what is near, the index there is, and the one
/// that comes from looking again.
fn follow(files: &Arc<Files>, kept: Kept, desk: &Arc<Desk>) {
    let near = (files.clone(), desk.clone());
    let _ = std::thread::Builder::new().spawn(move || {
        near.0.look_near();
        near.1.news();
    });
    let (files, desk) = (files.clone(), desk.clone());
    let _ = std::thread::Builder::new().spawn(move || {
        if files.renew() {
            desk.news();
        }
        if !kept.wanted() {
            return;
        }
        let old = kept.old(Duration::from_secs(5));
        let mut child = if old {
            refresher(&kept.variables()).spawn().ok()
        } else {
            None
        };
        // It ends when this one does, or a little later if somebody else was
        // already at it.
        let mut left = 20;
        while left > 0 {
            std::thread::sleep(Duration::from_millis(50));
            if files.renew() {
                desk.news();
            }
            let running = child
                .as_mut()
                .is_some_and(|c| matches!(c.try_wait(), Ok(None)));
            if !running {
                left -= 1;
            }
        }
    });
}

/// In which folder each line ran: what the log of the engagement says, and
/// what the daemon remembers since it started.
fn learn(folders: &simple::Folders, desk: &Arc<Desk>, config: &Config) {
    let (folders, desk) = (folders.clone(), desk.clone());
    let engage = config.engage.clone();
    let _ = std::thread::Builder::new().spawn(move || {
        let current = Current::read(&engage);
        if !current.engagement.is_empty() {
            let logged = nosh_engage::log::read(&current.folder);
            let mut known = folders
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for entry in logged {
                let folder = entry.dir.to_string_lossy().into_owned();
                known.insert(simple::mark(&entry.command), folder);
            }
            drop(known);
            desk.news();
        }
        let told =
            Client::connect(&runtime::dir()).and_then(|mut c| c.ask("pick-folders", &[""; 0]));
        let Ok(told) = told else { return };
        let text = told.text(0);
        let mut parts = text.split('\0');
        let mut known = folders
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        while let (Some(line), Some(folder)) = (parts.next(), parts.next()) {
            if let Ok(line) = u64::from_str_radix(line, 16) {
                known.insert(line, folder.to_owned());
            }
        }
        drop(known);
        desk.news();
    });
}

/// `nosh locate`
fn locate(args: &[String]) -> ExitCode {
    let (mut folders, mut nul, mut quiet) = (false, false, false);
    let mut limit = usize::MAX;
    let mut words: Vec<String> = Vec::new();
    let mut todo = "";
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-d" => folders = true,
            "-0" => nul = true,
            "-n" => match args.next().and_then(|n| n.parse().ok()) {
                Some(count) => limit = count,
                None => return usage(),
            },
            "--quiet" => quiet = true,
            "--refresh" | "--status" => todo = arg.trim_start_matches('-'),
            "--" => words.extend(args.by_ref().cloned()),
            option if option.starts_with('-') && option.len() > 1 => return usage(),
            word => words.push(word.replace(' ', "\\ ")),
        }
    }
    let here = Here::new();
    let home = disk::home();
    let kept = Kept::new(&home, &here.config.pick);
    match todo {
        "refresh" => {
            if quiet {
                build::be_nice();
            }
            return match kept.refresh(threads(quiet)) {
                Ok(_) => ExitCode::SUCCESS,
                Err(error) => {
                    eprintln!("nosh: {}: {error}", kept.path.display());
                    ExitCode::FAILURE
                }
            };
        }
        "status" => return status(&kept),
        _ if words.is_empty() => return usage(),
        _ => {}
    }
    // The first time there is nothing to look in: it takes a moment.
    if kept.open().is_err()
        && let Err(error) = kept.refresh(threads(false))
    {
        eprintln!("nosh: {}: {error}", kept.path.display());
        return ExitCode::FAILURE;
    }
    let visited = folders.then(Vec::new);
    let old = kept.old(Duration::from_secs(60));
    let variables = kept.variables();
    let cwd = cwd(&home);
    let files = Files::new(kept, &home, &cwd, visited);
    files.renew();
    let query = Query::parse(&words.join(" "));
    let found = files.find(&query, limit, &|| false).unwrap_or_default();
    // The next one will know what is new; nobody waits for it now.
    if old {
        let _ = refresher(&variables).spawn();
    }
    let mut out = Vec::new();
    for (path, _) in &found.paths {
        out.extend_from_slice(path.as_os_str().as_bytes());
        out.push(if nul { 0 } else { b'\n' });
    }
    // Whoever reads can leave before the end (`| head`).
    let _ = io::stdout().write_all(&out);
    if found.paths.is_empty() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

/// Few, and fewer when nobody is waiting.
fn threads(quiet: bool) -> usize {
    crate::list::threads().min(if quiet { 4 } else { 8 })
}

fn status(kept: &Kept) -> ExitCode {
    let Ok(index) = kept.open() else {
        return ExitCode::FAILURE;
    };
    let size = std::fs::metadata(&kept.path).map_or(0, |m| m.len());
    println!("path {}", kept.path.display());
    println!("files {}", index.entries());
    println!("folders {}", index.folders().len());
    println!("size {size}");
    println!("age {}", kept.age().unwrap_or_default().as_secs());
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::looked_for;
    use crate::files::written;
    use std::path::Path;

    #[test]
    fn what_is_half_written_is_looked_for() {
        let (home, cwd) = (Path::new("/home/x"), Path::new("/home/x/a/b"));
        for (what, typed, want) in [
            ("files", "", ""),
            ("files", "scans/fu", "scans/fu"),
            ("files", "./fu", "fu"),
            ("files", "../fu", "/home/x/a/fu"),
            ("files", "../../../../../fu", "/fu"),
            ("wordlists", "~/SecLists/Discovery/raft", "raft"),
            ("wordlists", "/etc/passwd", ""),
            ("history", "../x", "../x"),
        ] {
            assert_eq!(looked_for(typed, what, home, cwd), want, "{what} {typed}");
        }
    }

    #[test]
    fn a_path_is_written_the_short_way() {
        let (home, cwd) = (Path::new("/home/x"), Path::new("/home/x/scans"));
        for (path, text, value) in [
            ("/home/x/scans/a/b", "a/b", "a/b"),
            ("/home/x/scans", "~/scans", "/home/x/scans"),
            ("/home/x/y", "~/y", "/home/x/y"),
            ("/home/x", "~", "/home/x"),
            ("/etc/hosts", "/etc/hosts", "/etc/hosts"),
        ] {
            assert_eq!(
                written(Path::new(path), home, cwd),
                (text.to_owned(), value.into()),
                "{path}"
            );
        }
    }
}
