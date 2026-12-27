//! The tools, tables and templates, each unpacked the first time somebody asks.

use crate::pack::{Part, Unpack};
use crate::tool::{Choice, Text, Tool};
use std::sync::OnceLock;

struct Index {
    /// Every name a tool is known by, sorted.
    names: Vec<(&'static str, usize)>,
    places: Vec<usize>,
    tools: Vec<OnceLock<Tool>>,
}

fn index() -> &'static Index {
    static INDEX: OnceLock<Index> = OnceLock::new();
    INDEX.get_or_init(|| {
        let places = Unpack::part(Part::Places).list(Unpack::number);
        Index {
            names: Unpack::part(Part::Names).list(|from| (from.text(), from.number())),
            tools: places.iter().map(|_| OnceLock::new()).collect(),
            places,
        }
    })
}

/// The tool a command is, by its name, one of its aliases, or a path to it.
pub fn find(command: &str) -> Option<&'static Tool> {
    let index = index();
    let name = command.rsplit('/').next()?;
    let at = index.names.binary_search_by(|(n, _)| (*n).cmp(name)).ok()?;
    let (_, number) = *index.names.get(at)?;
    let place = *index.places.get(number)?;
    let tool = index.tools.get(number)?;
    Some(tool.get_or_init(|| Tool::read(&mut Unpack::at(place))))
}

/// Every name [`find`] knows, sorted.
pub fn names() -> impl Iterator<Item = &'static str> {
    index().names.iter().map(|(name, _)| *name)
}

/// A tool as a list shows it: this does not unpack its spec.
#[derive(Debug, Clone, Copy)]
pub struct Summary {
    pub name: &'static str,
    pub category: &'static str,
    pub text: Text,
}

pub fn summaries() -> &'static [Summary] {
    static ALL: OnceLock<Vec<Summary>> = OnceLock::new();
    ALL.get_or_init(|| {
        Unpack::part(Part::Tools).list(|from| Summary {
            name: from.text(),
            category: from.text(),
            text: from.both(),
        })
    })
}

/// A choice of a table: a mode of hashcat, a script of nmap.
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    /// What is typed.
    pub value: &'static str,
    pub text: Text,
    /// Its section, or its categories separated by commas.
    pub category: &'static str,
    /// What people call it, besides its name.
    pub words: &'static str,
    /// How a hash of this mode starts.
    pub signature: &'static str,
    /// It stands for several entries (`vuln`, of nmap).
    pub group: bool,
    pub deprecated: bool,
}

struct Table {
    name: &'static str,
    place: usize,
    entries: OnceLock<Vec<Entry>>,
}

/// A table of `specs/datos/`, by the name a [`crate::Value`] gives.
pub fn table(name: &str) -> &'static [Entry] {
    static TABLES: OnceLock<Vec<Table>> = OnceLock::new();
    let tables = TABLES.get_or_init(|| {
        Unpack::part(Part::Tables).list(|from| Table {
            name: from.text(),
            place: from.number(),
            entries: OnceLock::new(),
        })
    });
    tables.iter().find(|t| t.name == name).map_or(&[], |table| {
        table
            .entries
            .get_or_init(|| Unpack::at(table.place).list(entry))
    })
}

fn entry(from: &mut Unpack) -> Entry {
    let (value, text, category) = (from.text(), from.both(), from.text());
    let (words, signature, bits) = (from.text(), from.text(), from.number());
    Entry {
        value,
        text,
        category,
        words,
        signature,
        group: bits & 1 != 0,
        deprecated: bits & 2 != 0,
    }
}

/// What to offer for a kind when the flag has no choices of its own.
pub fn suggestions(kind: &str) -> &'static [Choice] {
    static VALUES: OnceLock<Vec<(&'static str, Vec<Choice>)>> = OnceLock::new();
    VALUES
        .get_or_init(|| {
            Unpack::part(Part::Values).list(|from| (from.text(), from.list(Choice::read)))
        })
        .iter()
        .find(|(name, _)| *name == kind)
        .map_or(&[], |(_, choices)| choices)
}
