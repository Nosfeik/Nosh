//! The log of an engagement: `log.tsv`, a line per command, with tabs between
//! the columns so that a person, `column`, `awk` or a spreadsheet can read it.
//!
//! ```text
//! id  started                        took        status  target       shell       dir      command
//! 1   2026-12-26T19:40:41.123-06:00      12.345    0     10.10.11.42  pts/3.4121  /work    nmap -sC ...
//! ```
//!
//! The line is written when the command starts, and what it took and how it
//! ended are filled in later in their place, whose width is always the same: a
//! machine that dies in the middle of a scan leaves the scan written down.
//! Tabs, newlines and backslashes of a command are `\t`, `\n` and `\\`.

use crate::folder::{private, write};
use crate::time::Stamp;
use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LOG: &str = "log.tsv";
const NOTES: &str = "notes.tsv";
const EVIDENCE: &str = "evidence.tsv";
const OUTPUT: &str = "output";

const HEAD: &str = "id\tstarted\ttook\tstatus\ttarget\tshell\tdir\tcommand\n";
/// The widths of `took` and `status`.
const TOOK: usize = 10;
const STATUS: usize = 3;

/// A command that ran, or is running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: u64,
    pub started: Stamp,
    /// `None` while it runs, or when its end was never known.
    pub took: Option<Duration>,
    pub status: Option<i32>,
    pub target: String,
    /// The terminal and the process of the shell: `pts/3.4121`.
    pub shell: String,
    pub dir: PathBuf,
    pub command: String,
}

/// What is known when it starts. The start and the shell tell it apart.
#[derive(Debug, Clone, Copy)]
pub struct Start<'a> {
    pub started: Stamp,
    pub shell: &'a str,
    pub target: &'a str,
    pub dir: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    pub when: Stamp,
    pub target: String,
    pub text: String,
}

/// Writes down that a command started.
pub fn start(folder: &Path, start: &Start<'_>, command: &str) -> io::Result<u64> {
    append(folder, start, command, None)
}

/// Writes down how it ended. `command` is only asked for when its start was
/// not written.
pub fn finish(
    folder: &Path,
    start: &Start<'_>,
    took: Option<Duration>,
    status: Option<i32>,
    command: impl FnOnce() -> Option<String>,
) -> io::Result<()> {
    let Ok(file) = open(&folder.join(LOG)) else {
        return Ok(());
    };
    file.lock()?;
    let Some((at, line)) = seek(&file, start.started, start.shell)? else {
        drop(file);
        if let Some(command) = command() {
            append(folder, start, &command, Some((took, status)))?;
        }
        return Ok(());
    };
    let end = columns(took, status);
    let mut fields = line.splitn(5, '\t');
    let before = fields.by_ref().take(2).map(|f| f.len() + 1).sum::<usize>();
    let width = fields.by_ref().take(2).map(|f| f.len() + 1).sum::<usize>();
    if width == end.len() + 1 {
        return file.write_all_at(end.as_bytes(), at + before as u64);
    }
    // Somebody took the blanks out.
    let mut all = String::new();
    (&file).seek(SeekFrom::Start(0))?;
    (&file).read_to_string(&mut all)?;
    let from = usize::try_from(at).unwrap_or(0) + before;
    all.replace_range(from..from + width - 1, &end);
    write(&folder.join(LOG), &all)
}

fn append(
    folder: &Path,
    start: &Start<'_>,
    command: &str,
    end: Option<(Option<Duration>, Option<i32>)>,
) -> io::Result<u64> {
    let file = open(&folder.join(LOG))?;
    file.lock()?;
    let size = file.metadata()?.len();
    let mut text = String::new();
    let mut id = 1;
    if size == 0 {
        text.push_str(HEAD);
    } else {
        let mut last = [0];
        file.read_exact_at(&mut last, size - 1)?;
        if last != *b"\n" {
            text.push('\n');
        }
        id = last_id(&file, size)? + 1;
    }
    let (took, status) = end.unwrap_or_default();
    let fields = [
        &id.to_string(),
        &start.started.text(),
        &columns(took, status),
        &escape(start.target),
        &escape(start.shell),
        &escape(start.dir),
        &escape(command),
    ];
    text.push_str(&fields.map(String::as_str).join("\t"));
    text.push('\n');
    file.write_all_at(text.as_bytes(), size)?;
    Ok(id)
}

fn columns(took: Option<Duration>, status: Option<i32>) -> String {
    let took = took.map_or("-".to_owned(), |t| format!("{:.3}", t.as_secs_f64()));
    let status = status.map_or("-".to_owned(), |s| s.to_string());
    format!("{took:>TOOK$}\t{status:>STATUS$}")
}

fn open(path: &Path) -> io::Result<File> {
    private().read(true).create(true).truncate(false).open(path)
}

/// The lines of the file from the last to the first, with their place.
fn backwards(file: &File, mut see: impl FnMut(u64, &str) -> bool) -> io::Result<()> {
    const CHUNK: u64 = 32 * 1024;
    let mut from = file.metadata()?.len();
    let mut rest: Vec<u8> = Vec::new();
    while from > 0 {
        let size = CHUNK.min(from);
        from -= size;
        let mut chunk = vec![0; usize::try_from(size).unwrap_or(0)];
        file.read_exact_at(&mut chunk, from)?;
        chunk.append(&mut rest);
        rest = chunk;
        while let Some(newline) = rest.iter().rposition(|b| *b == b'\n') {
            let line = rest.split_off(newline + 1);
            rest.pop();
            let at = from + rest.len() as u64 + 1;
            if !line.is_empty() && see(at, &String::from_utf8_lossy(&line)) {
                return Ok(());
            }
        }
    }
    see(0, &String::from_utf8_lossy(&rest));
    Ok(())
}

fn last_id(file: &File, _size: u64) -> io::Result<u64> {
    let mut id = 0;
    backwards(file, |_, line| {
        let first = line.split('\t').next().and_then(|n| n.parse().ok());
        id = first.unwrap_or(0);
        first.is_some()
    })?;
    Ok(id)
}

/// The line of a command that is running, from the end back.
fn seek(file: &File, started: Stamp, shell: &str) -> io::Result<Option<(u64, String)>> {
    let mut found = None;
    let text = started.text();
    backwards(file, |at, line| {
        let mut fields = line.split('\t').skip(1);
        let good = fields.next() == Some(&text) && fields.nth(3) == Some(&escape(shell));
        if good {
            found = Some((at, line.to_owned()));
        }
        good
    })?;
    Ok(found)
}

/// The number of a command, by what the shell knows of it.
pub fn find(folder: &Path, started: Stamp, shell: &str) -> Option<u64> {
    let file = File::open(folder.join(LOG)).ok()?;
    let (_, line) = seek(&file, started, shell).ok()??;
    line.split('\t').next()?.parse().ok()
}

/// All of it. A line that is not one (somebody wrote there) is left out.
pub fn read(folder: &Path) -> Vec<Entry> {
    rows(&folder.join(LOG))
        .filter_map(|fields| entry(&fields))
        .collect()
}

fn entry(fields: &[String]) -> Option<Entry> {
    let [id, started, took, status, target, shell, dir, command] = fields else {
        return None;
    };
    Some(Entry {
        id: id.trim().parse().ok()?,
        started: Stamp::parse(started)?,
        took: took
            .trim()
            .parse::<f64>()
            .ok()
            .and_then(|t| Duration::try_from_secs_f64(t).ok()),
        status: status.trim().parse().ok(),
        target: target.clone(),
        shell: shell.clone(),
        dir: PathBuf::from(dir),
        command: command.clone(),
    })
}

fn rows(path: &Path) -> impl Iterator<Item = Vec<String>> + use<> {
    let text = std::fs::read(path).unwrap_or_default();
    let text = String::from_utf8_lossy(&text).into_owned();
    let lines: Vec<Vec<String>> = text
        .lines()
        .map(|line| line.split('\t').map(unescape).collect())
        .collect();
    lines.into_iter()
}

pub fn note(folder: &Path, note: &Note) -> io::Result<()> {
    add_row(
        &folder.join(NOTES),
        "when\ttarget\tnote\n",
        &[&note.when.text(), &note.target, &note.text],
    )
}

pub fn notes(folder: &Path) -> Vec<Note> {
    rows(&folder.join(NOTES))
        .filter_map(|fields| match &fields[..] {
            [when, target, text] => Some(Note {
                when: Stamp::parse(when)?,
                target: target.clone(),
                text: text.clone(),
            }),
            _ => None,
        })
        .collect()
}

/// Marks a command as evidence. Marked twice, the last note is the one.
pub fn mark(folder: &Path, id: u64, text: &str) -> io::Result<()> {
    add_row(
        &folder.join(EVIDENCE),
        "id\twhen\tnote\n",
        &[&id.to_string(), &Stamp::now().text(), text],
    )
}

pub fn unmark(folder: &Path, id: u64) -> io::Result<()> {
    let path = folder.join(EVIDENCE);
    let text = std::fs::read_to_string(&path)?;
    let of = |line: &str| line.split('\t').next().and_then(|n| n.parse().ok()) == Some(id);
    let kept: String = text.split_inclusive('\n').filter(|l| !of(l)).collect();
    write(&path, &kept)
}

/// The note of each command that is evidence.
pub fn evidence(folder: &Path) -> BTreeMap<u64, String> {
    rows(&folder.join(EVIDENCE))
        .filter_map(|fields| match &fields[..] {
            [id, _, text] => Some((id.parse().ok()?, text.clone())),
            _ => None,
        })
        .collect()
}

/// Where what a command wrote is kept.
pub fn output_file(folder: &Path, id: u64) -> PathBuf {
    folder.join(OUTPUT).join(format!("{id}.txt"))
}

/// What a command wrote, as text: without colors, and with the lines a
/// progress bar wrote over only as they ended.
pub fn output(folder: &Path, id: u64) -> Option<String> {
    let bytes = std::fs::read(output_file(folder, id)).ok()?;
    let text = plain(&String::from_utf8_lossy(&bytes));
    (!text.trim().is_empty()).then_some(text)
}

fn add_row(path: &Path, head: &str, fields: &[&str]) -> io::Result<()> {
    let mut file = open(path)?;
    file.lock()?;
    let size = file.seek(SeekFrom::End(0))?;
    let fields: Vec<String> = fields.iter().map(|f| escape(f)).collect();
    let head = if size == 0 { head } else { "" };
    file.write_all(format!("{head}{}\n", fields.join("\t")).as_bytes())
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('x') => {
                let digits: String = chars.by_ref().take(2).collect();
                out.extend(
                    u32::from_str_radix(&digits, 16)
                        .ok()
                        .and_then(char::from_u32),
                );
            }
            Some(other) => out.push(other),
            None => out.push('\\'),
        }
    }
    out
}

/// Takes the escape sequences out, and what was written over.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut line = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\u{1b}' => match chars.next() {
                Some('[') => while chars.next().is_some_and(|c| !('@'..='~').contains(&c)) {},
                // Up to BEL or ESC \.
                Some(']' | 'P' | '_' | '^') => {
                    while let Some(c) = chars.next() {
                        if c == '\u{7}' || (c == '\u{1b}' && chars.next_if_eq(&'\\').is_some()) {
                            break;
                        }
                    }
                }
                Some('(' | ')' | '#') => {
                    chars.next();
                }
                _ => {}
            },
            '\r' => {
                if chars.peek().is_some_and(|c| *c != '\n' && *c != '\r') {
                    line.clear();
                }
            }
            '\n' => {
                out.push_str(line.trim_end());
                out.push('\n');
                line.clear();
            }
            '\u{8}' => {
                line.pop();
            }
            '\t' => line.push('\t'),
            c if c.is_control() => {}
            c => line.push(c),
        }
    }
    out.push_str(line.trim_end());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("nosh-log-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn at(millis: i64, shell: &str) -> Start<'_> {
        Start {
            started: Stamp(1_798_335_641_000 + millis),
            shell,
            target: "10.10.11.42",
            dir: "/work/ol meca",
        }
    }

    #[test]
    fn a_command_is_written_when_it_starts_and_completed_when_it_ends() {
        let dir = folder("order");
        let took = |ms| Some(Duration::from_millis(ms));
        assert_eq!(
            start(&dir, &at(0, "pts/1.10"), "nmap -p- $TARGET").unwrap(),
            1
        );
        assert_eq!(
            start(&dir, &at(0, "pts/2.11"), "printf 'a\tb\\n'\ntrue").unwrap(),
            2
        );
        let running = read(&dir);
        assert_eq!((running[0].took, running[0].status), (None, None));
        // The second one ends first, and a third one was never seen to start.
        let never = || panic!("it is written");
        finish(&dir, &at(0, "pts/2.11"), took(12), Some(0), never).unwrap();
        let other = || Some("whoami".to_owned());
        finish(&dir, &at(5, "pts/1.10"), took(1), Some(127), other).unwrap();
        finish(&dir, &at(0, "pts/1.10"), took(3_723_456), Some(130), never).unwrap();
        finish(&dir, &at(9, "pts/1.10"), took(3), Some(0), || None).unwrap();

        let all = read(&dir);
        let said: Vec<_> = all
            .iter()
            .map(|e| {
                (
                    e.id,
                    e.took.unwrap().as_millis(),
                    e.status.unwrap(),
                    e.command.as_str(),
                )
            })
            .collect();
        assert_eq!(
            said,
            [
                (1, 3_723_456, 130, "nmap -p- $TARGET"),
                (2, 12, 0, "printf 'a\tb\\n'\ntrue"),
                (3, 1, 127, "whoami"),
            ]
        );
        assert_eq!(all[0].dir, PathBuf::from("/work/ol meca"));
        assert_eq!(all[1].shell, "pts/2.11");
        let text = std::fs::read_to_string(dir.join(LOG)).unwrap();
        assert_eq!(text.lines().count(), 4);
        assert!(text.lines().all(|l| l.split('\t').count() == 8), "{text}");
        assert_eq!(find(&dir, at(0, "").started, "pts/2.11"), Some(2));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_somebody_edited() {
        let dir = folder("edited");
        start(&dir, &at(0, "a.1"), "one").unwrap();
        start(&dir, &at(1, "a.1"), "two").unwrap();
        let text = std::fs::read_to_string(dir.join(LOG)).unwrap();
        // Without the blanks, with a line written by hand, and no newline at the end.
        let text = text.replace("         -", "-").replace("  -", "-") + "# hola";
        std::fs::write(dir.join(LOG), text).unwrap();
        let took = Some(Duration::from_secs(2));
        finish(&dir, &at(0, "a.1"), took, Some(1), || None).unwrap();
        assert_eq!(start(&dir, &at(2, "a.1"), "three").unwrap(), 3);
        let all = read(&dir);
        assert_eq!(all.len(), 3);
        assert_eq!((all[0].took, all[0].status), (took, Some(1)));
        assert_eq!((all[1].took, all[1].command.as_str()), (None, "two"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_long_log_and_long_lines() {
        let dir = folder("long");
        let long = "x".repeat(70_000);
        for n in 0..20 {
            start(&dir, &at(n, "a.1"), if n % 3 == 0 { &long } else { "y" }).unwrap();
        }
        let took = Some(Duration::from_secs(1));
        finish(&dir, &at(0, "a.1"), took, Some(0), || None).unwrap();
        finish(&dir, &at(19, "a.1"), took, Some(0), || None).unwrap();
        let all = read(&dir);
        let done: Vec<u64> = all
            .iter()
            .filter(|e| e.took.is_some())
            .map(|e| e.id)
            .collect();
        assert_eq!((all.len(), done), (20, vec![1, 20]));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn notes_and_evidence() {
        let dir = folder("notes");
        assert_eq!((notes(&dir).len(), evidence(&dir).len()), (0, 0));
        let one = Note {
            when: Stamp(1_798_335_641_000),
            target: String::new(),
            text: "dos\nrenglones".to_owned(),
        };
        note(&dir, &one).unwrap();
        assert_eq!(notes(&dir), std::slice::from_ref(&one));
        mark(&dir, 3, "a").unwrap();
        mark(&dir, 12, "b").unwrap();
        mark(&dir, 3, "c").unwrap();
        assert_eq!(
            evidence(&dir),
            [(3, "c".to_owned()), (12, "b".to_owned())].into()
        );
        unmark(&dir, 3).unwrap();
        assert_eq!(evidence(&dir), [(12, "b".to_owned())].into());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_a_terminal_shows() {
        let text = "\x1b[1;32mok\x1b[0m\r\n10%\r50%\r100%\r\n\x1b]0;title\x07ab\x08c\n\x1b(Bfin";
        assert_eq!(plain(text), "ok\n100%\nac\nfin");
    }
}
