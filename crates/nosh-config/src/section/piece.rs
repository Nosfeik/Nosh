//! The pieces a prompt can have: their names, and what the settings can say
//! of each one.
//!
//! What a piece says, its drawing and its own options are in
//! `crates/nosh-prompt/src/piece/<name>.rs`. Adding one is that file, a line
//! in [`pieces!`](crate::pieces) and a test.

use super::{INVALID, Reader};
use crate::{Problem, Style};
use std::collections::BTreeMap;
use toml_edit::{Array, Item, Table, TableLike, Value, value};

/// Every piece, a line each: its variant, and its name in the settings, which
/// is also the name of its file. `$then` is a macro that takes the lines.
#[macro_export]
macro_rules! pieces {
    ($then:ident) => {
        $then! {
            // The usual ones, in the order they have.
            Result result;
            Machine machine;
            Dir dir;
            Git git;
            Vpn vpn;
            Target target;
            // The shell and the system.
            Time time;
            Took took;
            Jobs jobs;
            Vi vi;
            Nested nested;
            Direnv direnv;
            History history;
            Arch arch;
            Load load;
            Ram ram;
            Swap swap;
            Disk disk;
            Battery battery;
            Ip ip;
            Wifi wifi;
            Proxy proxy;
            // Languages, clouds and tools.
            Python python;
            Node node;
            Go go;
            Rust rust;
            Ruby ruby;
            Java java;
            Php php;
            Lua lua;
            Perl perl;
            Dotnet dotnet;
            Dart dart;
            Scala scala;
            Haskell haskell;
            Elixir elixir;
            Zig zig;
            Package package;
            Kube kube;
            Terraform terraform;
            Aws aws;
            Beanstalk beanstalk;
            Azure azure;
            Gcloud gcloud;
            Googlecred googlecred;
            Docker docker;
            Helm helm;
            Pulumi pulumi;
            Todo todo;
            Timew timew;
            Task task;
            Vcs vcs;
            // The work of a pentester.
            Engagement engagement;
            Scope scope;
            Identity identity;
            Ticket ticket;
            Proxychains proxychains;
            Listener listener;
            Android android;
            Text text;
            Text2 text2;
            Text3 text3;
        }
    };
}

macro_rules! listed {
    ($($variant:ident $name:ident;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub enum Piece {
            $($variant,)*
        }

        pub const PIECES: &[(&str, Piece)] = &[$((stringify!($name), Piece::$variant),)*];
    };
}

pieces!(listed);

impl Piece {
    /// The ones a prompt has when nobody has said which.
    pub const USUAL: &[Self] = &[
        Self::Result,
        Self::Machine,
        Self::Dir,
        Self::Git,
        Self::Vpn,
        Self::Target,
    ];

    pub fn name(self) -> &'static str {
        PIECES[self as usize].0
    }

    pub fn named(name: &str) -> Option<Self> {
        PIECES.iter().find(|p| p.0 == name).map(|p| p.1)
    }
}

/// `side = `: where a piece goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Side {
    Left,
    Right,
    /// In the line of the command when the rest has one of its own: before
    /// it, and at its right. In a single line they are the left and the right.
    Before,
    Beside,
}

pub const SIDE: &[(&str, Side)] = &[
    ("left", Side::Left),
    ("right", Side::Right),
    ("before", Side::Before),
    ("beside", Side::Beside),
];

/// `left = ["dir", "vpn"]`, `right`, `before` and `beside`: the pieces of a
/// side, in their order. The ones in none go where the layout says.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Lists {
    /// In the order of [`SIDE`].
    sides: [Option<Vec<Piece>>; SIDE.len()],
}

impl Lists {
    pub fn get(&self, side: Side) -> Option<&[Piece]> {
        self.sides[side as usize].as_deref()
    }

    pub fn set(&mut self, side: Side, pieces: Option<Vec<Piece>>) {
        self.sides[side as usize] = pieces;
    }

    /// The side a piece is in.
    pub fn side(&self, piece: Piece) -> Option<Side> {
        let has = |side: &Side| self.get(*side).is_some_and(|all| all.contains(&piece));
        SIDE.iter().map(|s| s.1).find(has)
    }

    pub(super) fn read(keys: &mut Reader<'_>, last: &Self) -> Self {
        let mut lists = Self::default();
        for (name, side) in SIDE {
            // `auto`, from a variable, is as if it was not there.
            let there = keys.get(
                name,
                None,
                &last.get(*side).map(<[Piece]>::to_vec),
                |value| {
                    let words: Vec<&str> = match value.as_str() {
                        Some("auto") => return Some(None),
                        Some(text) => text.split([',', ' ']).filter(|w| !w.is_empty()).collect(),
                        None => value
                            .as_array()?
                            .iter()
                            .map(Value::as_str)
                            .collect::<Option<_>>()?,
                    };
                    words
                        .into_iter()
                        .map(Piece::named)
                        .collect::<Option<_>>()
                        .map(Some)
                },
            );
            lists.set(*side, there);
        }
        lists
    }

    pub(super) fn write(&self, before: &Self, root: &mut Table) {
        for (name, side) in SIDE {
            let (now, was) = (self.get(*side), before.get(*side));
            if now == was {
                continue;
            }
            match now {
                Some(all) => {
                    super::set(root, name, all.iter().map(|p| p.name()).collect::<Array>())
                }
                None => super::set(root, name, "auto"),
            }
        }
    }
}

/// `show = `: when a piece with nothing special to say is there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Show {
    #[default]
    Useful,
    Always,
}

pub const SHOW: &[(&str, Show)] = &[("useful", Show::Useful), ("always", Show::Always)];

/// Whether a text is a value of a key.
type Valid = fn(&str) -> bool;

/// The keys every piece has. The others are the piece's own options.
const KEYS: &[(&str, Valid)] = &[
    ("side", |text| named(SIDE, text).is_some()),
    ("show", |text| named(SHOW, text).is_some()),
    ("icon", |text| text.chars().count() <= 8),
    ("word", |text| text.chars().count() <= 24),
    ("color", Style::valid),
    ("attention", Style::valid),
    ("wrong", Style::valid),
    ("with", |_| true),
    ("inside", |_| true),
];

/// The keys whose value is a list.
const LISTS: &[&str] = &["with", "inside"];

/// The colors by what a piece says: `like."*prod*" = "error bold"`.
const LIKE: &str = "like.";

fn named<T: Copy>(names: &[(&str, T)], text: &str) -> Option<T> {
    names.iter().find(|n| n.0 == text).map(|n| n.1)
}

/// What the settings say of one piece, `[piece.git]`: a text for each key,
/// however it was written (`true`, `3`, `["a", "b"]` is `a,b`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct Own {
    values: BTreeMap<String, String>,
}

impl Own {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.get(key).map(String::as_str)
    }

    /// `None` takes the key out. What is not valid is not taken.
    pub fn set(&mut self, key: &str, new: Option<&str>) {
        match new {
            Some(text) if valid(key, text) => {
                self.values.insert(key.to_owned(), text.to_owned());
            }
            Some(_) => {}
            None => {
                self.values.remove(key);
            }
        }
    }

    pub fn side(&self) -> Option<Side> {
        named(SIDE, self.get("side")?)
    }

    pub fn show(&self) -> Option<Show> {
        named(SHOW, self.get("show")?)
    }

    /// A key that is a list: `with`, `inside`.
    pub fn list(&self, key: &str) -> Option<Vec<&str>> {
        let text = self.get(key)?;
        Some(text.split(',').filter(|t| !t.is_empty()).collect())
    }

    /// The style for something that says `text`: the longest of the patterns
    /// that fit, which is the one that says more.
    pub fn like(&self, text: &str) -> Option<&str> {
        self.values
            .iter()
            .filter_map(|(key, style)| Some((key.strip_prefix(LIKE)?, style)))
            .filter(|(pattern, _)| fits(pattern, text))
            .max_by_key(|(pattern, _)| pattern.len())
            .map(|(_, style)| style.as_str())
    }

    /// The options only this piece has, with their values.
    pub fn options(&self) -> impl Iterator<Item = (&str, &str)> {
        self.values
            .iter()
            .map(|(key, text)| (key.as_str(), text.as_str()))
            .filter(|(key, _)| !key.starts_with(LIKE) && KEYS.iter().all(|k| k.0 != *key))
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

fn valid(key: &str, text: &str) -> bool {
    if key.starts_with(LIKE) {
        return Style::valid(text);
    }
    KEYS.iter().find(|k| k.0 == key).is_none_or(|k| k.1(text))
}

/// Whether a text is like a pattern: `*` is anything, `?` one letter.
pub fn fits(pattern: &str, text: &str) -> bool {
    let (pattern, text): (Vec<char>, Vec<char>) =
        (pattern.chars().collect(), text.chars().collect());
    let (mut p, mut t) = (0, 0);
    // Where the last `*` was, and how much of the text it has taken.
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        match pattern.get(p) {
            Some('*') => {
                star = Some((p, t));
                p += 1;
            }
            Some(c) if *c == '?' || *c == text[t] => {
                p += 1;
                t += 1;
            }
            _ => {
                let Some((at, taken)) = star else {
                    return false;
                };
                star = Some((at, taken + 1));
                (p, t) = (at + 1, taken + 1);
            }
        }
    }
    pattern[p..].iter().all(|c| *c == '*')
}

/// What is said of each piece. The ones nobody speaks of are not there.
pub type Owns = BTreeMap<Piece, Own>;

/// `[piece.git]` and its brothers, or `NOSH_PIECE[git.color]`.
pub(super) fn read(keys: &mut Reader<'_>, last: &Owns) -> Owns {
    let mut found = if keys.over { last.clone() } else { Owns::new() };
    let Some(table) = keys.table.get("piece").and_then(Item::as_table_like) else {
        return found;
    };
    let mut each = |name: &str, item: &Item| {
        let (piece, key) = name.split_once('.').unwrap_or((name, ""));
        let text = item.as_value().and_then(text_of);
        let Some(piece) = Piece::named(piece).filter(|_| !key.is_empty()) else {
            let key = format!("piece.{piece}");
            keys.problems
                .push(Problem::new(&key, "no hay una pieza así", item.span()));
            return;
        };
        match text {
            Some(text) if valid(key, &text) => {
                found.entry(piece).or_default().set(key, Some(&text));
            }
            _ => {
                let whole = format!("piece.{name}");
                let color = key.starts_with(LIKE) || ["color", "attention", "wrong"].contains(&key);
                let reason = if color { Style::INVALID } else { INVALID };
                keys.problems
                    .push(Problem::new(&whole, reason, item.span()));
                if let Some(good) = last.get(&piece).and_then(|own| own.get(key)) {
                    found.entry(piece).or_default().set(key, Some(good));
                }
            }
        }
    };
    for (name, item) in table.iter() {
        super::flatten(name, item, &mut each);
    }
    found
}

fn text_of(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.value().clone()),
        Value::Integer(number) => Some(number.value().to_string()),
        Value::Boolean(on) => Some(on.value().to_string()),
        Value::Array(all) => {
            let words: Option<Vec<&str>> = all.iter().map(Value::as_str).collect();
            Some(words?.join(","))
        }
        _ => None,
    }
}

/// As one would write it by hand.
fn value_of(key: &str, text: &str) -> Value {
    if LISTS.contains(&key) {
        let words = text.split(',').filter(|t| !t.is_empty());
        return words.collect::<Array>().into();
    }
    if valid_only_as_text(key) {
        return text.into();
    }
    match (text, text.parse::<i64>()) {
        ("true", _) => true.into(),
        ("false", _) => false.into(),
        (_, Ok(number)) => number.into(),
        _ => text.into(),
    }
}

fn valid_only_as_text(key: &str) -> bool {
    key.starts_with(LIKE) || KEYS.iter().any(|k| k.0 == key)
}

/// Writes what changed.
pub(super) fn write(root: &mut Table, new: &Owns, before: &Owns) {
    if new == before {
        return;
    }
    let none = Own::default();
    let hidden = || {
        let mut table = Table::new();
        table.set_implicit(true);
        Item::Table(table)
    };
    let all = root.entry("piece").or_insert_with(hidden);
    let Some(all) = all.as_table_like_mut() else {
        return;
    };
    for (_, piece) in PIECES {
        let (now, was) = (
            new.get(piece).unwrap_or(&none),
            before.get(piece).unwrap_or(&none),
        );
        if now == was {
            continue;
        }
        let table = all
            .entry(piece.name())
            .or_insert_with(|| Item::Table(Table::new()));
        let Some(table) = table.as_table_like_mut() else {
            continue;
        };
        for key in was.values.keys().filter(|k| !now.values.contains_key(*k)) {
            place(table, key, None);
        }
        for (key, text) in now
            .values
            .iter()
            .filter(|(k, v)| was.values.get(*k) != Some(*v))
        {
            place(table, key, Some(value_of(key, text)));
        }
        if table.is_empty() {
            all.remove(piece.name());
        }
    }
    if all.is_empty() {
        root.remove("piece");
    }
}

/// Writes or takes out a key. The patterns of `like` are in a table inside.
fn place(table: &mut dyn TableLike, key: &str, new: Option<Value>) {
    if let Some(pattern) = key.strip_prefix(LIKE) {
        let inner = table
            .entry("like")
            .or_insert_with(|| Item::Table(Table::new()));
        if let Some(inner) = inner.as_table_like_mut() {
            put(inner, pattern, new);
            if inner.is_empty() {
                table.remove("like");
            }
        }
        return;
    }
    put(table, key, new);
}

fn put(table: &mut dyn TableLike, key: &str, new: Option<Value>) {
    let Some(mut new) = new else {
        table.remove(key);
        return;
    };
    if let Some(old) = table.get(key).and_then(Item::as_value) {
        *new.decor_mut() = old.decor().clone();
    }
    table.insert(key, value(new));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, File};
    use std::path::Path;

    const TEXT: &str = "\
layout = \"classic\"

[piece.time]
side = \"right\" # where it was
seconds = true

[piece.git]
with = [\"git\", \"gh\"]
like.\"*main*\" = \"error bold\"
like.\"10.10.*\" = \"accent\"
";

    fn file(text: &str) -> File {
        File::of(Path::new("/nowhere/config.toml"), text).unwrap()
    }

    #[test]
    fn what_is_said_of_a_piece() {
        let file = file(TEXT);
        assert_eq!(file.problems(), []);
        let own = &file.config().prompt.own;
        let time = &own[&Piece::Time];
        assert_eq!(
            (time.side(), time.get("seconds")),
            (Some(Side::Right), Some("true"))
        );
        assert_eq!(time.options().collect::<Vec<_>>(), [("seconds", "true")]);
        let git = &own[&Piece::Git];
        assert_eq!(git.list("with"), Some(vec!["git", "gh"]));
        assert_eq!(git.like("main !1"), Some("error bold"));
        assert_eq!(git.like("10.10.1.2"), Some("accent"));
        assert_eq!(git.like("dev"), None);
    }

    #[test]
    fn what_makes_no_sense_is_told() {
        let file = file("[piece.time]\nside = \"up\"\ncolor = \"plaid\"\n[piece.clock]\nx = 1\n");
        let said: Vec<String> = file.problems().iter().map(ToString::to_string).collect();
        assert_eq!(
            said,
            [
                "2: piece.time.side: valor inválido",
                "3: piece.time.color: no es un color de la paleta ni uno como #ff8800",
                "5: piece.clock: no hay una pieza así",
            ]
        );
        assert!(file.config().prompt.own.is_empty());
    }

    #[test]
    fn it_is_written_as_by_hand() {
        let mut one = file(TEXT);
        one.choose(|c| {
            let time = c.prompt.own.entry(Piece::Time).or_default();
            time.set("side", Some("left"));
            time.set("seconds", None);
            time.set("color", Some("plaid"));
            let git = c.prompt.own.entry(Piece::Git).or_default();
            git.set("like.*main*", None);
            git.set("with", Some("git"));
            let took = c.prompt.own.entry(Piece::Took).or_default();
            took.set("decimals", Some("2"));
        });
        let text = one.text();
        assert!(text.contains("side = \"left\" # where it was\n"), "{text}");
        assert!(
            !text.contains("seconds") && !text.contains("plaid"),
            "{text}"
        );
        assert!(
            !text.contains("main") && text.contains("like.\"10.10.*\""),
            "{text}"
        );
        assert!(text.contains("with = [\"git\"]"), "{text}");
        assert!(text.contains("[piece.took]\ndecimals = 2\n"), "{text}");
        assert_eq!(file(&text).config(), one.config());
        // Everything out leaves nothing behind.
        one.update(|c| c.prompt.own.clear());
        assert!(!one.text().contains("piece"), "{}", one.text());
    }

    #[test]
    fn a_variable_goes_over_the_file() {
        let file = file(TEXT);
        let variables = BTreeMap::from([
            ("piece.time.seconds".to_owned(), "false".to_owned()),
            ("piece.vpn.icon".to_owned(), "V".to_owned()),
        ]);
        let config: Config = file.config().with(&variables);
        let time = &config.prompt.own[&Piece::Time];
        assert_eq!(
            (time.get("seconds"), time.side()),
            (Some("false"), Some(Side::Right))
        );
        assert_eq!(config.prompt.own[&Piece::Vpn].get("icon"), Some("V"));
    }

    #[test]
    fn patterns() {
        for (pattern, text, yes) in [
            ("*", "", true),
            ("*prod*", "eu-prod-1", true),
            ("prod", "eu-prod", false),
            ("10.10.*.4?", "10.10.11.42", true),
            ("*.htb", "dc01.olmeca.htb", true),
            ("*.htb", "olmeca.htb.com", false),
            ("a*b*c", "aXbXbc", true),
            ("", "x", false),
        ] {
            assert_eq!(fits(pattern, text), yes, "{pattern} {text}");
        }
    }
}
