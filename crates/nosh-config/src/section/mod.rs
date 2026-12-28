//! The typed model, one section per file.
//!
//! The keys are flat in the file (`accent = "blue"`), as the design has them;
//! the sections only split the work. Each key has its variable, which wins:
//! `NOSH_ACCENT`, `NOSH_PIECES=dir,vpn,target`.

pub mod engage;
pub mod line;
pub mod look;
pub mod pick;
pub mod piece;
pub mod prompt;
pub mod shape;
pub mod tools;
pub mod typed;

use crate::Problem;
pub use engage::{Engage, Secrets};
pub use line::{Commands, Line};
pub use look::Look;
pub use pick::Pick;
pub use piece::{Own, Piece};
pub use prompt::{Mark, Past, Prompt};
pub use shape::{Layout, Shape};
use std::collections::BTreeMap;
use toml_edit::{Item, Table, TableLike, Value, value};
pub use tools::Tools;
pub use typed::Typed;

/// Everything nosh can be told. A key missing in the file has its default.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Config {
    pub look: Look,
    pub line: Line,
    pub prompt: Prompt,
    pub pick: Pick,
    pub engage: Engage,
    pub tools: Tools,
}

/// The settings of one feature.
pub trait Section: Sized {
    /// Takes its values. `last` is what was in force: a value that makes no
    /// sense is reported and the last good one stays.
    fn read(keys: &mut Reader<'_>, last: &Self) -> Self;

    /// Puts in the file what is different from `before`, and nothing else.
    fn write(&self, before: &Self, root: &mut Table);
}

impl Config {
    fn take(keys: &mut Reader<'_>, last: &Self) -> Self {
        Self {
            look: Look::read(keys, &last.look),
            line: Line::read(keys, &last.line),
            prompt: Prompt::read(keys, &last.prompt),
            pick: Pick::read(keys, &last.pick),
            engage: Engage::read(keys, &last.engage),
            tools: Tools::read(keys, &last.tools),
        }
    }

    pub(crate) fn read(root: &Table, last: &Self, problems: &mut Vec<Problem>) -> Self {
        let mut keys = Reader {
            table: root,
            problems,
            over: false,
        };
        Self::take(&mut keys, last)
    }

    /// These settings with a shell's variables over them: `accent` for
    /// `NOSH_ACCENT`, and `styles.ip` for `NOSH_STYLES[ip]`.
    pub fn with(&self, variables: &BTreeMap<String, String>) -> Self {
        self.with_problems(variables, &mut Vec::new())
    }

    pub(crate) fn with_problems(
        &self,
        variables: &BTreeMap<String, String>,
        problems: &mut Vec<Problem>,
    ) -> Self {
        let mut root = Table::new();
        for (name, text) in variables {
            match name.split_once('.') {
                Some((table, key)) => {
                    let inner = root
                        .entry(table)
                        .or_insert_with(|| Item::Table(Table::new()));
                    if let Some(inner) = inner.as_table_mut() {
                        inner.insert(key, value(text.as_str()));
                    }
                }
                None => {
                    root.insert(name, value(text.as_str()));
                }
            }
        }
        let mut keys = Reader {
            table: &root,
            problems,
            over: true,
        };
        Self::take(&mut keys, self)
    }

    pub(crate) fn write(&self, before: &Self, root: &mut Table) {
        self.look.write(&before.look, root);
        self.line.write(&before.line, root);
        self.prompt.write(&before.prompt, root);
        self.pick.write(&before.pick, root);
        self.engage.write(&before.engage, root);
        self.tools.write(&before.tools, root);
    }
}

/// Reads keys and remembers what was wrong.
pub struct Reader<'a> {
    table: &'a Table,
    problems: &'a mut Vec<Problem>,
    /// The keys are variables of a shell, over settings already read: all are
    /// texts, and a missing one changes nothing.
    over: bool,
}

impl<'a> Reader<'a> {
    pub(crate) fn new(table: &'a Table, problems: &'a mut Vec<Problem>) -> Self {
        Self {
            table,
            problems,
            over: false,
        }
    }
}

/// Why a value is not taken, when there is nothing better to say.
const INVALID: &str = "valor inválido";

impl Reader<'_> {
    /// The value of `key` through `parse`: `default` when it is missing,
    /// `last` when `parse` refuses it.
    pub fn get<T: Clone>(
        &mut self,
        key: &str,
        default: T,
        last: &T,
        parse: impl FnOnce(&Value) -> Option<T>,
    ) -> T {
        self.get_or_say(key, default, last, |value| parse(value).ok_or(INVALID))
    }

    /// [`Reader::get`] where `parse` says why it refuses it.
    pub fn get_or_say<T: Clone>(
        &mut self,
        key: &str,
        default: T,
        last: &T,
        parse: impl FnOnce(&Value) -> Result<T, &'static str>,
    ) -> T {
        match self.table.get(key) {
            None | Some(Item::None) if self.over => last.clone(),
            None | Some(Item::None) => default,
            Some(item) => match item.as_value().ok_or(INVALID).and_then(parse) {
                Ok(value) => value,
                Err(reason) => {
                    self.problems.push(Problem::new(key, reason, item.span()));
                    last.clone()
                }
            },
        }
    }

    /// One of a few names.
    pub fn name<T: Copy>(&mut self, key: &str, names: &[(&str, T)], last: T) -> T {
        let default = names.first().map_or(last, |n| n.1);
        self.get(key, default, &last, |value| {
            let text = value.as_str()?;
            names.iter().find(|n| n.0 == text).map(|n| n.1)
        })
    }

    pub fn bool(&mut self, key: &str, default: bool, last: bool) -> bool {
        self.get(key, default, &last, |value| match value.as_str() {
            Some("1" | "on" | "yes" | "true") => Some(true),
            Some("0" | "off" | "no" | "false") => Some(false),
            _ => value.as_bool(),
        })
    }

    pub fn number(&mut self, key: &str, default: u32, last: u32) -> u32 {
        self.get(key, default, &last, |value| match value.as_str() {
            Some(text) => text.parse().ok(),
            None => u32::try_from(value.as_integer()?).ok(),
        })
    }

    /// A list of names: `["dir", "git"]`, or `dir,git` in a variable. One
    /// name nobody knows spoils the list.
    pub fn names<T: Copy + PartialEq>(
        &mut self,
        key: &str,
        names: &[(&str, T)],
        default: &[T],
        last: &[T],
    ) -> Vec<T> {
        let find = |text: &str| names.iter().find(|n| n.0 == text).map(|n| n.1);
        self.get(key, default.to_vec(), &last.to_vec(), |value| {
            if let Some(text) = value.as_str() {
                let words = text.split([',', ' ']).filter(|w| !w.is_empty());
                return words.map(find).collect();
            }
            value
                .as_array()?
                .iter()
                .map(|v| find(v.as_str()?))
                .collect()
        })
    }

    /// The pairs of a table of texts (`[styles]`), each accepted by `valid`.
    /// One that is not keeps its last good value.
    pub fn texts(
        &mut self,
        key: &str,
        last: &BTreeMap<String, String>,
        valid: impl Fn(&str) -> bool,
    ) -> BTreeMap<String, String> {
        let mut found = if self.over {
            last.clone()
        } else {
            BTreeMap::new()
        };
        let Some(table) = self.table.get(key).and_then(Item::as_table_like) else {
            return found;
        };
        for (name, item) in table.iter() {
            flatten(name, item, &mut |name, item| match item.as_str() {
                Some(text) if valid(text) => {
                    found.insert(name.to_owned(), text.to_owned());
                }
                _ => {
                    self.problems.push(Problem::new(
                        &format!("{key}.{name}"),
                        "valor inválido",
                        item.span(),
                    ));
                    if let Some(good) = last.get(name) {
                        found.insert(name.to_owned(), good.clone());
                    }
                }
            });
        }
        found
    }
}

/// `url.path = "x"` without quotes is a table inside a table for TOML; here
/// it is the kind `url.path`.
fn flatten(name: &str, item: &Item, found: &mut dyn FnMut(&str, &Item)) {
    match item.as_table_like() {
        Some(table) => {
            for (key, item) in table.iter() {
                flatten(&format!("{name}.{key}"), item, found);
            }
        }
        None => found(name, item),
    }
}

/// Writes `key` keeping the comment beside it.
pub fn set(table: &mut Table, key: &str, new: impl Into<Value>) {
    let mut new = new.into();
    if let Some(old) = table.get(key).and_then(Item::as_value) {
        *new.decor_mut() = old.decor().clone();
    }
    table[key] = value(new);
}

/// Writes one of a few names, if it changed.
pub fn set_name<T: PartialEq + Copy>(
    root: &mut Table,
    key: &str,
    names: &[(&str, T)],
    new: T,
    before: T,
) {
    if new != before
        && let Some((name, _)) = names.iter().find(|n| n.1 == new)
    {
        set(root, key, *name);
    }
}

/// Writes the pairs that changed of a table of texts.
pub fn set_texts(
    root: &mut dyn TableLike,
    key: &str,
    new: &BTreeMap<String, String>,
    before: &BTreeMap<String, String>,
) {
    if new == before {
        return;
    }
    let Some(table) = root
        .entry(key)
        .or_insert_with(|| Item::Table(Table::new()))
        .as_table_like_mut()
    else {
        return;
    };
    for name in before.keys().filter(|k| !new.contains_key(*k)) {
        table.remove(name);
        remove_dotted(table, name);
    }
    for (name, text) in new.iter().filter(|(k, v)| before.get(*k) != Some(*v)) {
        remove_dotted(table, name);
        put(table, name, text.as_str().into());
    }
}

/// [`set`] for a table that can be inside a line.
fn put(table: &mut dyn TableLike, key: &str, mut new: Value) {
    if let Some(old) = table.get(key).and_then(Item::as_value) {
        *new.decor_mut() = old.decor().clone();
    }
    table.insert(key, value(new));
}

/// Takes out a `url.path = ` written without quotes, as tables.
fn remove_dotted(table: &mut dyn TableLike, name: &str) {
    if let Some((first, rest)) = name.split_once('.')
        && let Some(inner) = table.get_mut(first).and_then(Item::as_table_like_mut)
    {
        inner.remove(rest);
        remove_dotted(inner, rest);
    }
}
