//! What a spec says, unpacked. `docs/SPECS.md` explains each field.

use crate::ValueKind;
use crate::pack::{Part, Unpack};
use std::sync::OnceLock;

/// A line in both languages; the Spanish one can be missing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Text {
    pub en: &'static str,
    pub es: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Es,
    En,
}

impl Lang {
    /// The one rule of nosh for all that it says: Spanish, whatever the
    /// language of the system is, and English with `NOSH_LANG=en`. In zsh,
    /// `_nosh_lang` says the same.
    pub fn named(text: &str) -> Self {
        if text.starts_with("en") {
            Self::En
        } else {
            Self::Es
        }
    }

    /// The one of this process.
    pub fn chosen() -> Self {
        static CHOSEN: OnceLock<Lang> = OnceLock::new();
        *CHOSEN.get_or_init(|| Self::named(&std::env::var("NOSH_LANG").unwrap_or_default()))
    }

    pub fn say(self, spanish: &'static str, english: &'static str) -> &'static str {
        match self {
            Self::Es => spanish,
            Self::En => english,
        }
    }
}

impl Text {
    pub fn get(self, lang: Lang) -> &'static str {
        match lang {
            Lang::Es if !self.es.is_empty() => self.es,
            _ => self.en,
        }
    }
}

/// What a value is, of the closed list in `specs/tipos.json`.
#[derive(Clone, Copy)]
pub struct Kind(&'static KindInfo);

struct KindInfo {
    name: &'static str,
    group: &'static str,
    var: &'static str,
    path: &'static str,
    secret: bool,
    text: Text,
    paint: ValueKind,
}

impl PartialEq for Kind {
    fn eq(&self, other: &Self) -> bool {
        self.0.name == other.0.name
    }
}

impl Eq for Kind {}

impl std::fmt::Debug for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.name)
    }
}

impl Kind {
    pub fn named(name: &str) -> Option<Self> {
        kinds().iter().find(|k| k.name == name).map(Self)
    }

    pub fn name(self) -> &'static str {
        self.0.name
    }

    /// `net`, `cred`, `file`, `web`, `num`, `choice`, `mobile`, `data`
    pub fn group(self) -> &'static str {
        self.0.group
    }

    /// The session's variable that fills it (`TARGET`), or nothing.
    pub fn var(self) -> &'static str {
        self.0.var
    }

    /// `read`, `write`, `dir`, `write_dir`, or nothing when it is no path.
    pub fn path(self) -> &'static str {
        self.0.path
    }

    /// To be dimmed on the screen and kept out of the history.
    pub fn secret(self) -> bool {
        self.0.secret
    }

    pub fn text(self) -> Text {
        self.0.text
    }

    /// The same, as the painter tells them apart.
    pub fn paint(self) -> ValueKind {
        self.0.paint
    }

    fn read(from: &mut Unpack) -> Self {
        let kinds = kinds();
        // `build.rs` only writes numbers of the list.
        Self(kinds.get(from.number()).unwrap_or(&kinds[0]))
    }
}

fn kinds() -> &'static [KindInfo] {
    static KINDS: OnceLock<Vec<KindInfo>> = OnceLock::new();
    KINDS.get_or_init(|| {
        Unpack::part(Part::Kinds).list(|from| {
            let name = from.text();
            KindInfo {
                name,
                group: from.text(),
                var: from.text(),
                path: from.text(),
                secret: from.number() == 1,
                text: from.both(),
                paint: ValueKind::named(name).unwrap_or(ValueKind::Any),
            }
        })
    })
}

/// How a tool joins its flags and their values (`specs/sintaxis.json`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Syntax {
    pub name: &'static str,
    /// `--flag=value`
    pub eq: bool,
    /// `--flag value`
    pub space: bool,
    /// `-fvalue`
    pub short_glued: bool,
    /// `-f=value`, and the `=` is not part of the value.
    pub short_eq: bool,
    /// `-abc` is `-a -b -c`.
    pub cluster: bool,
    /// One or two dashes, the same flag.
    pub either_dash: bool,
    /// A unique prefix of a long flag is that flag.
    pub abbrev: bool,
    /// A switch takes `=true` and `=false`.
    pub bool_eq: bool,
    /// Flags may come after the positionals.
    pub interleave: bool,
    /// `--` ends the flags.
    pub end: bool,
    /// nmap: `-sCV` is `-sC -sV`.
    pub scan_types: bool,
}

fn syntaxes() -> &'static [Syntax] {
    static SYNTAXES: OnceLock<Vec<Syntax>> = OnceLock::new();
    SYNTAXES.get_or_init(|| {
        Unpack::part(Part::Syntaxes).list(|from| {
            let name = from.text();
            let bits = from.number();
            let bit = |at: u32| bits >> at & 1 == 1;
            Syntax {
                name,
                eq: bit(0),
                space: bit(1),
                short_glued: bit(2),
                short_eq: bit(3),
                cluster: bit(4),
                either_dash: bit(5),
                abbrev: bit(6),
                bool_eq: bit(7),
                interleave: bit(8),
                end: bit(9),
                scan_types: bit(10),
            }
        })
    })
}

#[derive(Debug)]
pub struct Tool {
    /// The command as it is usually typed, its other names, its own flags,
    /// arguments and sub-commands.
    pub command: Command,
    pub category: &'static str,
    pub tags: Vec<&'static str>,
    pub syntax: Syntax,
    /// The spec has every flag of the tool.
    pub complete: bool,
    /// Somebody compared each flag with the tool's help.
    pub reviewed: bool,
    /// The flags come from the tool's own parser, not from reading its help.
    pub parsed: bool,
}

impl Tool {
    pub fn name(&self) -> &'static str {
        self.command.name
    }

    /// A draft that says next to nothing: its parser or its help gave a couple
    /// of flags and that was all (`netexec`). Better to ask somebody else.
    pub fn hollow(&self) -> bool {
        let root = &self.command;
        !self.reviewed && root.flags.len() < 3 && root.commands.is_empty() && root.args.is_empty()
    }

    /// Whether a flag that is not in the spec can be called wrong. Not with a
    /// draft made from the text of a help, nor with one whose parser gave next
    /// to nothing.
    pub fn sure(&self) -> bool {
        let root = &self.command;
        let whole = root.flags.len() > 4 || !root.commands.is_empty();
        self.complete && whole && (self.reviewed || (self.parsed && root.flag("--help").is_some()))
    }
}

/// The tool itself, or one of its sub-commands.
#[derive(Debug)]
pub struct Command {
    pub name: &'static str,
    pub aliases: Vec<&'static str>,
    pub text: Text,
    pub flags: Vec<Flag>,
    pub args: Vec<Arg>,
    pub commands: Vec<Command>,
}

impl Command {
    /// A flag of this very command, written exactly so.
    pub fn flag(&self, name: &str) -> Option<&Flag> {
        self.flags.iter().find(|f| f.names.contains(&name))
    }

    pub fn command(&self, name: &str) -> Option<&Command> {
        self.commands
            .iter()
            .find(|c| c.name == name || c.aliases.contains(&name))
    }
}

#[derive(Debug, Clone)]
pub struct Flag {
    /// As they are typed, dashes included; the usual one first.
    pub names: Vec<&'static str>,
    /// `None` for a switch.
    pub value: Option<Box<Value>>,
    pub text: Text,
    /// The section of the help it is in.
    pub group: &'static str,
    pub repeat: bool,
    /// Valid after a sub-command too.
    pub global: bool,
    pub required: bool,
    pub deprecated: bool,
    pub excludes: Vec<&'static str>,
    pub requires: Vec<&'static str>,
}

impl Flag {
    pub fn is(&self, name: &str) -> bool {
        self.names.contains(&name)
    }
}

/// A positional argument.
#[derive(Debug, Clone)]
pub struct Arg {
    pub value: Value,
    pub text: Text,
    pub repeat: bool,
}

/// The only way a flag and its value go together, when it is not the syntax's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sep {
    Syntax,
    /// `--flag=value`
    Equals,
    /// `-T4`
    Glued,
    /// `-x value`
    Space,
}

/// How many words a value takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Words {
    One,
    Exactly(usize),
    /// One or more, up to the next flag.
    Some,
    /// Any, up to the next flag.
    Any,
}

#[derive(Debug, Clone)]
pub struct Value {
    pub kind: Kind,
    /// Other kinds it may be.
    pub or: Vec<Kind>,
    /// What the wordlist is for: `dirs`, `passwords`...
    pub purpose: &'static str,
    /// The word the help uses for it.
    pub name: &'static str,
    pub default: &'static str,
    /// What may follow the value in the same word: `:KEYWORD`.
    pub suffix: &'static str,
    /// Between several values in one word: `,`.
    pub list: &'static str,
    pub sep: Sep,
    pub words: Words,
    /// The flag also works with no value.
    pub optional: bool,
    /// `@file` reads it from a file.
    pub at_file: bool,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub choices: Vec<Choice>,
    /// The name of the table with the choices, for [`crate::table`].
    pub table: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    pub value: &'static str,
    pub text: Text,
}

impl Choice {
    pub(crate) fn read(from: &mut Unpack) -> Self {
        Self {
            value: from.text(),
            text: from.both(),
        }
    }
}

impl Tool {
    pub(crate) fn read(from: &mut Unpack) -> Self {
        let category = from.text();
        let tags = from.strings();
        let syntaxes = syntaxes();
        let syntax = syntaxes.get(from.number()).unwrap_or(&syntaxes[0]);
        let bits = from.number();
        let sets = from.list(|from| from.list(Flag::read));
        Self {
            category,
            tags,
            syntax: *syntax,
            complete: bits & 1 != 0,
            reviewed: bits & 2 != 0,
            parsed: bits & 4 != 0,
            command: Command::read(from, &sets),
        }
    }
}

impl Command {
    fn read(from: &mut Unpack, sets: &[Vec<Flag>]) -> Self {
        let name = from.text();
        let aliases = from.strings();
        let text = from.both();
        let used = from.list(Unpack::number);
        let mut flags = from.list(Flag::read);
        for set in used {
            flags.extend(sets.get(set).into_iter().flatten().cloned());
        }
        Self {
            name,
            aliases,
            text,
            flags,
            args: from.list(|from| Arg {
                repeat: from.number() == 1,
                text: from.both(),
                value: Value::read(from),
            }),
            commands: from.list(|from| Self::read(from, sets)),
        }
    }
}

impl Flag {
    fn read(from: &mut Unpack) -> Self {
        let bits = from.number();
        let bit = |at: u32| bits >> at & 1 == 1;
        Self {
            names: from.strings(),
            text: from.both(),
            group: from.text(),
            excludes: if bit(5) { from.strings() } else { Vec::new() },
            requires: if bit(6) { from.strings() } else { Vec::new() },
            value: bit(4).then(|| Box::new(Value::read(from))),
            repeat: bit(0),
            global: bit(1),
            required: bit(2),
            deprecated: bit(3),
        }
    }
}

impl Value {
    fn read(from: &mut Unpack) -> Self {
        let bits = from.number();
        let bit = |at: u32| bits >> at & 1 == 1;
        let kind = Kind::read(from);
        let mut texts = (8..14).map(|at| if bit(at) { from.text() } else { "" });
        let mut next = || texts.next().unwrap_or_default();
        let (purpose, name, list, default, suffix, table) =
            (next(), next(), next(), next(), next(), next());
        let words = match if bit(4) { from.number() } else { 0 } {
            0 => Words::One,
            1 => Words::Some,
            2 => Words::Any,
            n => Words::Exactly(n - 2),
        };
        let or = if bit(5) {
            from.list(Kind::read)
        } else {
            Vec::new()
        };
        let choices = if bit(6) {
            from.list(Choice::read)
        } else {
            Vec::new()
        };
        let mut limit = || {
            if bit(7) {
                from.text().parse().ok()
            } else {
                None
            }
        };
        Self {
            kind,
            or,
            purpose,
            name,
            default,
            suffix,
            list,
            sep: match bits & 3 {
                1 => Sep::Equals,
                2 => Sep::Glued,
                3 => Sep::Space,
                _ => Sep::Syntax,
            },
            words,
            optional: bit(2),
            at_file: bit(3),
            min: limit(),
            max: limit(),
            choices,
            table,
        }
    }
}
