//! Paths: there, half written, about to be made, or missing.

use super::{Mark, Subject, add};
use crate::world::PathKind;
use nosh_spec::ValueKind;

/// These run what follows somewhere else: a path that is not here can very
/// well be there.
const ELSEWHERE: &[&str] = &[
    "ssh",
    "adb",
    "docker",
    "podman",
    "kubectl",
    "evil-winrm",
    "chroot",
    "objection",
    "frida",
];

fn is_place(hint: ValueKind) -> bool {
    matches!(
        hint,
        ValueKind::File | ValueKind::NewFile | ValueKind::Dir | ValueKind::Wordlist
    )
}

fn is_text(hint: ValueKind) -> bool {
    matches!(
        hint,
        ValueKind::Text | ValueKind::Number | ValueKind::Header | ValueKind::Command
    )
}

/// A path that is there. A long one has its folders apart, so that its name is
/// what is seen; a wordlist always. `full` is the text with its variables.
pub fn found(text: &str, full: &str, wordlist: bool) -> Vec<Mark> {
    let name = text.trim_end_matches('/').rfind('/').map_or(0, |at| at + 1);
    let folders = full
        .trim_end_matches('/')
        .split('/')
        .filter(|f| !f.is_empty())
        .count()
        .saturating_sub(1);
    let kind = if wordlist { "path.wordlist" } else { "path" };
    if name > 0 && (wordlist || folders >= 3) {
        vec![
            Mark::new(0, name, "path.folder"),
            Mark::new(name, text.len(), kind),
        ]
    } else {
        vec![Mark::new(0, text.len(), kind)]
    }
}

/// Longer than any path can be: it is not worth asking the disk.
const LONGEST: usize = 4096;

/// Something that exists. Any word can be: `cat notes`.
pub fn existing(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.expanded?;
    // What a tool reads as text is not a path by chance.
    if (is_text(subject.hint) && !text.contains('/')) || text.is_empty() || text.len() > LONGEST {
        return None;
    }
    match subject.path(text) {
        PathKind::Dir | PathKind::File => {
            let wordlist = subject.hint == ValueKind::Wordlist;
            Some(found(subject.text, text, wordlist))
        }
        _ => folder_of_pattern(subject, text),
    }
}

/// `/etc/*.conf`: the pattern is not a name, but its folder is.
fn folder_of_pattern(subject: &Subject<'_>, text: &str) -> Option<Vec<Mark>> {
    let sign = text.find(['*', '?', '[', '{'])?;
    let end = text[..sign].rfind('/')? + 1;
    if end < 2
        || subject.expanded != Some(subject.text)
        || subject.path(&text[..end]) != PathKind::Dir
    {
        return None;
    }
    Some(vec![Mark::new(0, end, "path")])
}

/// `@body.json`, `field=@photo.png`: what follows the sign is read from disk.
pub fn at_file(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.expanded?;
    let at = text.find('@')? + 1;
    if (at > 1 && !text[..at].ends_with("=@")) || subject.text != text || at == text.len() {
        return None;
    }
    let file = text[at..].split(';').next()?;
    if subject.path(file) != PathKind::File {
        return None;
    }
    let mut marks = Vec::new();
    if at > 1 {
        marks.push(Mark::new(0, at - 2, "key"));
        marks.push(Mark::new(at - 2, at - 1, "assign.sign"));
    }
    marks.push(Mark::new(at - 1, at, "url.sign"));
    add(&mut marks, at, found(file, file, false));
    Some(marks)
}

/// `/usr/bin:/bin`, `/home/x/loot:/loot`: those that are there. Nothing is
/// missing among them: half of a `PATH` often is.
pub fn several(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    if !text.starts_with(['/', '~', '.', nosh_line::HOLE])
        || ![":/", ":~", ":.", ":\u{FFFC}"]
            .iter()
            .any(|sign| text.contains(sign))
        || text.len() > LONGEST
        || is_place(subject.hint)
    {
        return None;
    }
    let mut marks = Vec::new();
    let mut at = 0;
    for piece in text.split(':') {
        if at > 0 {
            marks.push(Mark::new(at - 1, at, "url.sign"));
        }
        let there = piece.starts_with(['/', '~', '.'])
            && matches!(subject.path(piece), PathKind::Dir | PathKind::File);
        if there {
            marks.push(Mark::new(at, at + piece.len(), "path"));
        }
        at += piece.len() + 1;
    }
    Some(marks)
}

pub fn missing(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.expanded?;
    let place = is_place(subject.hint);
    let looks = ["/", "~", "./", "../"].iter().any(|s| text.starts_with(s));
    if text.is_empty()
        || text.len() > LONGEST
        || text == "-"
        || is_text(subject.hint)
        || !(place || looks)
        // A pattern, or the `=ls` of zsh.
        || text.contains(['*', '?', '[', '{', '('])
        || text.starts_with('=')
    {
        return None;
    }
    // hashcat takes `file:column` and ffuf `list:NAME`.
    let file = match subject.hint {
        ValueKind::Wordlist => text.rsplit_once(':').map_or(text, |(file, _)| file),
        _ => text,
    };
    if file.len() < text.len() && subject.path(file) == PathKind::File {
        let end = subject.text.rfind(':').unwrap_or(subject.text.len());
        let mut marks = found(&subject.text[..end], file, true);
        marks.push(Mark::new(
            end,
            (end + 1).min(subject.text.len()),
            "url.sign",
        ));
        return Some(marks);
    }
    let kind = match subject.path(file) {
        PathKind::Dir | PathKind::File => "path",
        PathKind::Unknown => return None,
        // `/api/v1/users` can be a route: only where a file is read is it
        // missing.
        _ if !place => "path.new",
        PathKind::New if subject.hint == ValueKind::NewFile => "path.new",
        // A file or something else: nobody can say that it is missing.
        _ if subject.loose => return None,
        _ if subject.typing => "path.partial",
        _ if ELSEWHERE.contains(&subject.tool) || lists(subject, text) => return None,
        _ => "path.missing",
    };
    subject.whole(kind)
}

/// `a.txt,b.txt` where one file goes: some tools take several.
fn lists(subject: &Subject<'_>, text: &str) -> bool {
    text.contains(',') && matches!(subject.hint, ValueKind::File | ValueKind::Wordlist)
}
