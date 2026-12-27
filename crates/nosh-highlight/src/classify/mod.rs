//! Tells values apart by their shape, helped by what the option takes.
//!
//! A classifier is a function from a [`Subject`] to the marks it leaves on
//! it, or `None` when the value is not one of its own. To add one: write it
//! in a file here, put it in [`CLASSIFIERS`] at the place it deserves (the
//! first that answers wins), and give its kinds a style in
//! `nosh-config/src/theme.rs`.
//!
//! Three rules hold for all of them. When it is not sure, a classifier says
//! `None`: a plain word bothers nobody. Only what is certainly wrong gets an
//! error kind. And each one reads the text a fixed number of times, because
//! somebody will paste a megabyte.

mod body;
pub mod credentials;
pub mod hash;
mod header;
mod mobile;
mod oddities;
pub mod pair;
pub mod path;
mod ports;
mod prose;
mod shape;
pub mod target;
pub mod url;

use crate::place::Place;
use crate::regions::Kind;
use crate::world::{PathKind, World};
use nosh_spec::ValueKind;

/// A value, and what is known about where it stands.
#[derive(Clone, Copy)]
pub struct Subject<'a> {
    /// Without quotes. Each expansion is one `nosh_line::HOLE`.
    pub text: &'a str,
    /// The text with the variables filled in, when all are known.
    pub expanded: Option<&'a str>,
    /// What the option before it, or its place, says it is.
    pub hint: ValueKind,
    /// The name of that in the specs (`duration`), which says more; empty when
    /// there is no spec.
    pub kind: &'a str,
    /// The command's name, without folder; empty when there is none.
    pub tool: &'a str,
    pub option: Option<&'a str>,
    /// It may be something else than the hint says.
    pub loose: bool,
    /// The cursor is at its end: it may be half written.
    pub typing: bool,
    /// What a hash of 32 digits is here, when `-m` or `--format` say it.
    pub digest: Option<Kind>,
    /// The words the command puts its own in place of, besides `FUZZ`.
    pub keywords: &'a [String],
    pub place: &'a Place,
    pub world: &'a dyn World,
}

impl<'a> Subject<'a> {
    /// The same place with another text, for a value inside a value.
    pub fn with(&self, text: &'a str, hint: ValueKind) -> Self {
        Self {
            text,
            expanded: (!text.contains(nosh_line::HOLE)).then_some(text),
            hint,
            kind: "",
            option: None,
            loose: false,
            ..*self
        }
    }

    pub fn path(&self, path: &str) -> PathKind {
        self.place.path(self.world, path)
    }

    /// Marks all of it as one thing.
    pub fn whole(&self, kind: Kind) -> Option<Vec<Mark>> {
        Some(vec![Mark::new(0, self.text.len(), kind)])
    }
}

/// A piece of the subject's text, in bytes, and its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mark {
    pub start: usize,
    pub end: usize,
    pub kind: Kind,
}

impl Mark {
    pub fn new(start: usize, end: usize, kind: Kind) -> Self {
        Self { start, end, kind }
    }

    pub fn moved(self, by: usize) -> Self {
        Self {
            start: self.start + by,
            end: self.end + by,
            ..self
        }
    }
}

/// Puts the marks of a piece that starts at `by` with the others.
pub fn add(marks: &mut Vec<Mark>, by: usize, more: impl IntoIterator<Item = Mark>) {
    marks.extend(more.into_iter().map(|m| m.moved(by)));
}

pub type Classifier = fn(&Subject<'_>) -> Option<Vec<Mark>>;

pub const CLASSIFIERS: &[(&str, Classifier)] = &[
    ("header", header::classify),
    ("token", credentials::token),
    ("its own way", oddities::classify),
    ("credentials", credentials::classify),
    ("url", url::classify),
    ("share", url::share),
    ("hash", hash::classify),
    ("ports", ports::classify),
    ("mac", target::mac),
    ("address", target::address),
    ("forward", ports::forward),
    ("device", target::device),
    ("mobile", mobile::classify),
    ("path", path::existing),
    ("read from a file", path::at_file),
    ("pair", pair::classify),
    ("body", body::classify),
    ("service", target::service),
    ("interface", target::interface),
    ("domain", target::domain),
    ("several paths", path::several),
    ("missing path", path::missing),
    ("shape", shape::classify),
    ("prose", prose::classify),
];

pub fn classify(subject: &Subject<'_>) -> Vec<Mark> {
    let mut marks = CLASSIFIERS
        .iter()
        .find_map(|(_, classifier)| classifier(subject))
        .unwrap_or_default();
    // Nothing is wrong while it is being written: `10.10.10.256` can still
    // lose its last number.
    if subject.typing {
        for mark in &mut marks {
            mark.kind = match mark.kind {
                "ip.bad" => "ip",
                "port.bad" => "port",
                kind => kind,
            };
        }
    }
    placeholders(subject, &mut marks);
    marks
}

/// `FUZZ`, `FUZ2Z`, `^USER^`: what a tool will put its own words in. They go
/// over whatever is around them.
fn placeholders(subject: &Subject<'_>, marks: &mut Vec<Mark>) {
    let text = subject.text;
    let mut all = |name: &str| {
        marks.extend(
            text.match_indices(name)
                .map(|(at, _)| Mark::new(at, at + name.len(), "placeholder")),
        );
    };
    if text.contains("FUZ") {
        for name in ["FUZZ", "FUZ2Z", "FUZ3Z", "FUZ4Z", "FUZ5Z"] {
            all(name);
        }
    }
    if text.contains('^') {
        for name in ["^USER^", "^PASS^", "^USER64^", "^PASS64^"] {
            all(name);
        }
    }
    for name in subject.keywords.iter().filter(|k| !k.is_empty()) {
        all(name);
    }
    // Where sqlmap is told to inject.
    if subject.tool == "sqlmap"
        && matches!(
            subject.option,
            Some("-u" | "--url" | "--data" | "--cookie" | "-H" | "--header" | "--headers")
        )
    {
        all("*");
    }
}
