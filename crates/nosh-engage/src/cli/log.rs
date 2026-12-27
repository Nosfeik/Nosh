//! `nosh log` and `nosh note`: what was done, to look at it, to mark it and to
//! take it to the report.

use super::{Desk, Done, keep, usage};
use crate::export::{self, Report};
use crate::log::{self, Entry, Note};
use crate::say::say;
use crate::time::{Stamp, took};
use crate::{folder, line};
use std::path::{Path, PathBuf};

const USAGE: &str = "log [show] [ID] [FILTROS] | export [FILTROS] [-o FILE] | mark [ID] NOTE | unmark ID | keep COMMAND | on | off | path\n\
     FILTROS: -n N, --since T, --until T, --tool NAME, --target X, --failed, --marked, --eng NAME";

pub fn run(desk: &Desk, args: &[&str]) -> Done {
    match args {
        ["on"] => switch(desk, true),
        ["off"] => switch(desk, false),
        ["path"] => {
            println!(
                "{}",
                desk.folder.of(desk.engaged()?).join("log.tsv").display()
            );
            Ok(())
        }
        ["keep", rest @ ..] => keep::run(desk, rest),
        ["mark", rest @ ..] if !rest.is_empty() => mark(desk, rest),
        ["unmark", id] => {
            let folder = desk.folder.of(desk.engaged()?);
            let id = id.parse().map_err(|_| usage("log unmark ID"))?;
            log::unmark(&folder, id).map_err(|e| e.to_string())
        }
        ["export", rest @ ..] => export(desk, rest),
        ["show", id] | [id] if id.parse::<u64>().is_ok() => one(desk, id.parse().unwrap_or(0)),
        ["show", rest @ ..] => show(desk, rest),
        rest => show(desk, rest),
    }
}

/// `nosh note TEXT`; without a text, the notes there are.
pub fn note(desk: &Desk, args: &[&str]) -> Done {
    let folder = desk.folder.of(desk.engaged()?);
    let text = args.join(" ");
    if text.trim().is_empty() {
        for note in log::notes(&folder) {
            println!(
                "{}  {}",
                desk.ink.paint(
                    "comment",
                    &format!("{} {}", note.when.date(), note.when.clock())
                ),
                note.text
            );
        }
        return Ok(());
    }
    let note = Note {
        when: Stamp::now(),
        target: desk.read()?.target.unwrap_or_default(),
        text,
    };
    log::note(&folder, &note).map_err(|e| e.to_string())
}

fn switch(desk: &Desk, on: bool) -> Done {
    desk.engaged()?;
    desk.change(|e| e.log = on)?;
    Ok(())
}

/// Which entries are wanted.
#[derive(Default)]
struct Filter {
    last: Option<usize>,
    since: Option<Stamp>,
    until: Option<Stamp>,
    tool: Option<String>,
    target: Option<String>,
    failed: bool,
    marked: bool,
    /// Another engagement than the one in force.
    name: Option<String>,
    file: Option<PathBuf>,
}

impl Filter {
    fn read(args: &[&str]) -> Result<Self, String> {
        let mut filter = Self::default();
        let mut args = args.iter();
        while let Some(arg) = args.next() {
            let (name, stuck) = match arg.split_once('=') {
                Some((name, value)) => (name, Some(value.to_owned())),
                None => (*arg, None),
            };
            let mut value = || {
                stuck
                    .clone()
                    .or_else(|| args.next().map(|a| (*a).to_owned()))
                    .ok_or_else(|| usage(USAGE))
            };
            let time = |text: String| {
                Stamp::wanted(&text, Stamp::now())
                    .ok_or_else(|| format!("{text}: {}", say("no es una hora", "is not a time")))
            };
            match name {
                "-n" => filter.last = Some(value()?.parse().map_err(|_| usage(USAGE))?),
                "--since" => filter.since = Some(time(value()?)?),
                "--until" => filter.until = Some(time(value()?)?),
                "--tool" => filter.tool = Some(value()?),
                "--target" => filter.target = Some(value()?),
                "--eng" => filter.name = Some(value()?),
                "-o" | "--output" => filter.file = Some(PathBuf::from(value()?)),
                "--failed" => filter.failed = true,
                "--marked" => filter.marked = true,
                _ => return Err(usage(USAGE)),
            }
        }
        Ok(filter)
    }

    /// Whether it is about the commands themselves: then the notes, which have
    /// no tool nor end, are left out.
    fn narrow(&self) -> bool {
        self.tool.is_some() || self.failed || self.marked
    }

    fn when(&self, when: Stamp) -> bool {
        self.since.is_none_or(|since| when >= since) && self.until.is_none_or(|until| when <= until)
    }

    fn wants(&self, entry: &Entry, marked: bool) -> bool {
        self.when(entry.started)
            && (!self.marked || marked)
            && (!self.failed || entry.status.is_some_and(|s| s != 0))
            && self
                .target
                .as_ref()
                .is_none_or(|t| entry.target.contains(t.as_str()) || entry.command.contains(t))
            && self
                .tool
                .as_ref()
                .is_none_or(|t| line::tools(&entry.command).iter().any(|x| x == t))
    }

    /// What is wanted of an engagement, and its folder.
    fn take(&self, desk: &Desk) -> Result<Report, String> {
        let name = match &self.name {
            Some(name) if folder::good_name(name) && desk.folder.exists(name) => name.as_str(),
            Some(name) => {
                return Err(format!("{name}: {}", say("no existe", "does not exist")));
            }
            None => desk.engaged()?,
        };
        let folder = desk.folder.of(name);
        let evidence = log::evidence(&folder);
        let mut entries = log::read(&folder);
        entries.retain(|e| self.wants(e, evidence.contains_key(&e.id)));
        entries.sort_by_key(|e| (e.started, e.id));
        if let Some(last) = self.last {
            entries.drain(..entries.len().saturating_sub(last));
        }
        let mut notes = log::notes(&folder);
        let first = entries.first().filter(|_| self.last.is_some());
        let from = first.map(|e| e.started);
        notes.retain(|n| {
            !self.narrow()
                && self.when(n.when)
                && from.is_none_or(|from| n.when >= from)
                && self
                    .target
                    .as_ref()
                    .is_none_or(|t| n.target.contains(t.as_str()))
        });
        Ok(Report {
            name: name.to_owned(),
            engagement: desk.folder.read(name)?,
            folder,
            entries,
            notes,
            evidence,
        })
    }
}

fn mark(desk: &Desk, args: &[&str]) -> Done {
    let folder = desk.folder.of(desk.engaged()?);
    let entries = log::read(&folder);
    let given = args.first().and_then(|id| id.parse::<u64>().ok());
    let (id, words) = match given {
        Some(id) => (Some(id), &args[1..]),
        None => (entries.last().map(|e| e.id), args),
    };
    let id = id.filter(|id| entries.iter().any(|e| e.id == *id));
    let id = id.ok_or_else(|| say("no está en la bitácora", "is not in the log").to_owned())?;
    log::mark(&folder, id, &words.join(" ")).map_err(|e| e.to_string())
}

fn export(desk: &Desk, args: &[&str]) -> Done {
    let filter = Filter::read(args)?;
    let text = export::markdown(&filter.take(desk)?);
    match &filter.file {
        Some(path) => folder::write(path, &text).map_err(|e| format!("{}: {e}", path.display())),
        None => {
            print(&text);
            Ok(())
        }
    }
}

fn one(desk: &Desk, id: u64) -> Done {
    let folder = desk.folder.of(desk.engaged()?);
    let entry = log::read(&folder).into_iter().find(|e| e.id == id);
    let entry = entry.ok_or_else(|| {
        format!(
            "{id}: {}",
            say("no está en la bitácora", "is not in the log")
        )
    })?;
    let ink = &desk.ink;
    let mut out = format!("{}\n", entry.command);
    let dim = |text: &str| ink.paint("key", text);
    let end = match (entry.took, entry.status) {
        (Some(time), status) => format!("  {}{}", dim(&took(time)), result(desk, status)),
        (None, _) => String::new(),
    };
    out += &format!(
        "{}{end}\n",
        dim(&format!(
            "{} {}",
            entry.started.date(),
            entry.started.clock()
        ))
    );
    out += &format!(
        "{}  {}\n",
        ink.paint("path", &super::eng::short(&entry.dir)),
        ink.paint("ip", &entry.target)
    );
    if let Some(note) = log::evidence(&folder).get(&id) {
        out += &format!("{}\n", ink.paint("var.mine", note));
    }
    if let Some(output) = log::output(&folder, id) {
        out += &format!("\n{output}\n");
    }
    print(&out);
    Ok(())
}

fn result(desk: &Desk, status: Option<i32>) -> String {
    match status {
        Some(0) => String::new(),
        Some(code) => format!("  {}", desk.ink.failed(&format!("× {code}"))),
        None => format!("  {}", desk.ink.paint("key", "?")),
    }
}

/// A table, a line for each. In a terminal, what fits.
fn show(desk: &Desk, args: &[&str]) -> Done {
    let mut filter = Filter::read(args)?;
    if args.is_empty() && desk.ink.colored() {
        filter.last = Some(30);
    }
    let report = filter.take(desk)?;
    let ink = &desk.ink;
    let columns = if ink.colored() { width() } else { usize::MAX };
    let ids = report.entries.last().map_or(1, |e| e.id.to_string().len());
    let targets = report.entries.iter().map(|e| e.target.chars().count());
    let targets = targets.max().unwrap_or(0).min(24);
    let mut out = String::new();
    let mut day = String::new();
    for row in report.rows() {
        let when = row.when();
        if when.date() != day {
            day = when.date();
            out += &format!("{}\n", ink.paint("comment", &day));
        }
        let clock = ink.paint("comment", &when.clock());
        match row {
            export::Row::Note(note) => {
                let text = cut(&note.text, columns.saturating_sub(ids + 10));
                out += &format!("{:ids$} {clock} {}\n", "", ink.paint("var.mine", &text));
            }
            export::Row::Command(entry) => {
                let note = report.evidence.get(&entry.id);
                let time = entry.took.map_or("…".to_owned(), took);
                let status = match entry.status {
                    Some(0) => String::new(),
                    Some(code) => format!("× {code}"),
                    None => "?".to_owned(),
                };
                let pad = 6usize.saturating_sub(status.chars().count());
                let id = format!("{:>ids$}", entry.id);
                let left = ids + 10 + 8 + 7 + targets + 2;
                let command = cut(&entry.command, columns.saturating_sub(left).max(20));
                out += &format!(
                    "{} {clock} {} {} {} {}\n",
                    ink.paint(if note.is_some() { "ip" } else { "comment" }, &id),
                    ink.paint("key", &format!("{time:>7}")),
                    format_args!("{}{:pad$}", ink.failed(&status), ""),
                    ink.paint(
                        "ip.mask",
                        &format!("{:targets$}", cut(&entry.target, targets))
                    ),
                    ink.paint("url.path", &command),
                );
                if let Some(note) = note.filter(|n| !n.is_empty()) {
                    let blank = " ".repeat(ids + 10 + 8 + 7 + targets + 1);
                    let room = columns.saturating_sub(blank.len() + 1).max(20);
                    out += &format!("{blank}{}\n", ink.paint("ip", &cut(note, room)));
                }
            }
        }
    }
    print(&out);
    Ok(())
}

/// One line of at most `width` letters.
fn cut(text: &str, width: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.chars().count() <= width {
        return line;
    }
    let kept: String = line.chars().take(width.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

fn width() -> usize {
    // SAFETY: all zeros is a valid winsize, and the pointer is to it.
    let columns = unsafe {
        let mut size: libc::winsize = std::mem::zeroed();
        libc::ioctl(1, libc::TIOCGWINSZ, &raw mut size);
        size.ws_col
    };
    if columns == 0 {
        80
    } else {
        usize::from(columns)
    }
}

/// To the output, without a word if nobody wants the rest (`| head`).
fn print(text: &str) {
    use std::io::Write;
    let _ = std::io::stdout().write_all(text.as_bytes());
}

/// Where the output of a command goes, made ready.
pub fn output_place(folder: &Path, id: u64) -> Result<PathBuf, String> {
    let path = log::output_file(folder, id);
    let dir = path.parent().unwrap_or(folder);
    std::os::unix::fs::DirBuilderExt::mode(std::fs::DirBuilder::new().recursive(true), 0o700)
        .create(dir)
        .map_err(|e| e.to_string())?;
    Ok(path)
}
