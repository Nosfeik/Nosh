//! `nosh eng`, `target`, `log`, `note`: they change the files, and tell the
//! daemon, which tells the shells.

mod eng;
mod keep;
mod log;
mod target;

use crate::bar;
use crate::current::Current;
use crate::folder::{Engagement, Folder};
use crate::keeper;
use crate::say::say;
use crate::service::history;
use crate::target::Target;
use nosh_config::section::Engage;
use nosh_config::{Config, Depth, Mode, Style, Theme};
use nosh_core::disk::Disk;
use nosh_core::{Shell, runtime};
use nosh_daemon::Client;
use std::collections::BTreeMap;
use std::io::{IsTerminal, Read, Write};
use std::process::ExitCode;

/// What went wrong, to be written and end with an error.
type Done = Result<(), String>;

/// `nosh target|eng|log|note ...`, the name of the command first.
pub fn cli(args: &[String]) -> ExitCode {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let Some((command, args)) = args.split_first() else {
        return ExitCode::from(2);
    };
    if *command == "redact" {
        return redact();
    }
    let done = Desk::open().and_then(|desk| match *command {
        "target" => target::run(&desk, args),
        "eng" => eng::run(&desk, args),
        "log" => log::run(&desk, args),
        "note" => log::note(&desk, args),
        _ => Err(String::new()),
    });
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(reason) => {
            if !reason.is_empty() {
                eprintln!("nosh: {reason}");
            }
            ExitCode::FAILURE
        }
    }
}

/// `nosh redact`: a line and the secrets known before come in, and what the
/// daemon would answer to `history` goes out, both joined with NUL. For a
/// shell without a daemon.
fn redact() -> ExitCode {
    let mut input = Vec::new();
    if std::io::stdin().read_to_end(&mut input).is_err() {
        return ExitCode::FAILURE;
    }
    let input = String::from_utf8_lossy(&input);
    let mut fields = input.split('\0').map(str::to_owned);
    let line = fields.next().unwrap_or_default();
    let known: Vec<String> = fields.collect();
    let shell = Shell {
        cwd: std::env::current_dir().unwrap_or_default(),
        home: std::env::var_os("HOME").unwrap_or_default().into(),
        ..Shell::default()
    };
    let answer = history(&line, &known, &shell, &Disk::default(), &config().engage);
    match std::io::stdout().write_all(answer.join("\0").as_bytes()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}

/// How a command is written, for who wrote it wrong.
fn usage(text: &str) -> String {
    format!("{} {text}", say("uso:", "usage:"))
}

/// What every command works with.
struct Desk {
    settings: Engage,
    folder: Folder,
    /// The engagement in force; empty when there is none.
    name: String,
    ink: Ink,
}

impl Desk {
    fn open() -> Result<Self, String> {
        let config = config();
        let folder = Folder::find(&config.engage)
            .ok_or_else(|| say("no hay HOME", "there is no HOME").to_owned())?;
        Ok(Self {
            name: folder.current(),
            folder,
            ink: Ink::new(&config),
            settings: config.engage,
        })
    }

    fn read(&self) -> Result<Engagement, String> {
        self.folder.read(&self.name)
    }

    /// The name of the engagement in force, for what only makes sense in one.
    fn engaged(&self) -> Result<&str, String> {
        if self.name.is_empty() {
            return Err(say("no hay engagement activo", "no engagement is active").to_owned());
        }
        Ok(&self.name)
    }

    /// Changes the one in force and tells everybody.
    fn change(&self, change: impl FnOnce(&mut Engagement)) -> Result<Engagement, String> {
        let before = self.read()?;
        let after = self.folder.edit(&self.name, change)?;
        self.tell();
        if before.target != after.target {
            self.bar(after.target.as_deref());
        }
        Ok(after)
    }

    fn bar(&self, target: Option<&str>) {
        let target = target.and_then(|t| Target::parse(t).ok());
        bar::tell(&self.settings.nosbar, target.as_ref());
    }

    /// The daemon reads the files again and tells the shells. When it cannot
    /// be there, the shells read what is left in its folder.
    fn tell(&self) {
        let dir = runtime::dir();
        let told = nosh_daemon::up(&dir)
            .and_then(|_| Client::connect(&dir))
            .and_then(|mut client| client.ask("engage", &["refresh"]));
        if told.is_err() && runtime::prepare(&dir).is_ok() {
            let _ = keeper::snapshot(&dir, &Current::read(&self.settings));
        }
    }
}

/// The settings, with the variables of this process over them.
fn config() -> Config {
    let file = nosh_config::path().and_then(|path| nosh_config::File::open(&path).ok());
    let config = file.map(|f| f.config().clone()).unwrap_or_default();
    let variables: BTreeMap<String, String> = std::env::vars_os()
        .filter_map(|(name, value)| {
            let name = name.into_string().ok()?;
            let key = name.strip_prefix("NOSH_")?.to_ascii_lowercase();
            Some((key, value.into_string().ok()?))
        })
        .collect();
    config.with(&variables)
}

/// The colors of what is written, when it is written to a terminal.
struct Ink(Option<Theme>);

impl Ink {
    fn new(config: &Config) -> Self {
        let set = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
        let plain = !std::io::stdout().is_terminal() || set("NO_COLOR").is_some();
        if plain {
            return Self(None);
        }
        let depth = match (set("NOSH_COLORS"), set("COLORTERM")) {
            (Some(depth), _) => Depth::parse(&depth),
            (None, Some(_)) => Depth::True,
            _ => Depth::Ansi256,
        };
        // The shell knows the background of the terminal, and says it.
        let system = set("NOSH_BACKGROUND")
            .and_then(|b| Mode::of_background(&b))
            .unwrap_or(Mode::Dark);
        Self(Some(Theme::new(config, system, depth)))
    }

    fn colored(&self) -> bool {
        self.0.is_some()
    }

    /// `× 1`, as in the prompt.
    fn failed(&self, text: &str) -> String {
        let style = self.0.as_ref().and_then(|theme| {
            let style = Style::parse("error bold", &theme.palette)?;
            Some(style.sgr(theme.depth))
        });
        match style {
            Some(style) if !text.is_empty() => format!("{style}{text}\x1b[0m"),
            _ => text.to_owned(),
        }
    }

    /// `text` as something of that kind is painted in the line.
    fn paint(&self, kind: &str, text: &str) -> String {
        match &self.0 {
            Some(theme) if !text.is_empty() => format!("{}{text}\x1b[0m", theme.sgr(kind)),
            _ => text.to_owned(),
        }
    }
}

/// Fills with blanks up to `width`, counting letters.
fn pad(text: &str, width: usize) -> String {
    format!("{text:width$}")
}
