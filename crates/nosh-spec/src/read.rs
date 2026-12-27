//! Reads the words of a command with what its spec says, one after another.
//!
//! ```no_run
//! let mut reader = nosh_spec::Reader::new(nosh_spec::find("nmap").unwrap());
//! for word in ["-p", "80", "-sCV", "10.10.10.5"] {
//!     println!("{word}: {:?}", reader.word(word));
//! }
//! ```
//!
//! The words come without quotes, and with [`HOLE`] where something is only
//! known when the line runs (`$PORT`), as `nosh_line::Word::cook` gives them.

use crate::tool::{Arg, Command, Flag, Sep, Tool, Value, Words};

/// The same as `nosh_line::HOLE`.
pub const HOLE: char = '\u{FFFC}';

pub type FlagValue = (&'static Flag, &'static Value);

/// What a word is.
#[derive(Debug, Clone)]
pub enum Seen {
    /// A sub-command.
    Command(&'static Command),
    /// One flag or several, with the value stuck to it if there is one.
    Flags(Vec<Piece>),
    /// The value of the flag before it.
    Value(&'static Flag, &'static Value),
    /// A positional argument.
    Arg(&'static Arg),
    /// `--`
    End,
    /// From here on it is another command line, with this word as its name if
    /// it is the first.
    Line,
    /// There goes a sub-command, and the tool has none by that name.
    NotACommand,
    /// The spec does not expect anything here.
    Extra,
}

/// Part of a word, in bytes of its text.
#[derive(Debug, Clone, Copy)]
pub struct Piece {
    pub from: usize,
    pub to: usize,
    pub what: What,
}

#[derive(Debug, Clone, Copy)]
pub enum What {
    Flag(&'static Flag),
    /// The `=`.
    Sign,
    Value(&'static Flag, &'static Value),
    /// The tool has no such flag.
    Unknown,
    /// Not in the spec, but the spec may not have them all; or it depends on a
    /// variable.
    Maybe,
    /// A value stuck to a flag that takes none, or to one nobody knows.
    Loose,
}

/// What can come in the next word.
#[derive(Debug, Clone, Copy, Default)]
pub struct Next {
    /// The value of the flag before.
    pub value: Option<FlagValue>,
    /// The flag before also works alone, or has enough: the rest can come too.
    pub open: bool,
    pub commands: &'static [Command],
    pub arg: Option<&'static Arg>,
    pub flags: bool,
    /// Another command line.
    pub line: bool,
}

#[derive(Debug, Clone, Copy)]
struct Owed {
    flag: &'static Flag,
    value: &'static Value,
    /// Words that have to come, and those that can.
    least: usize,
    most: usize,
}

#[derive(Debug, Clone)]
pub struct Reader {
    tool: &'static Tool,
    /// The tool, and the sub-commands that were typed.
    path: Vec<&'static Command>,
    owed: Option<Owed>,
    given: Vec<&'static Flag>,
    place: usize,
    only_words: bool,
    line: bool,
}

enum Found {
    Yes(&'static Flag),
    Several,
    No,
}

impl Reader {
    pub fn new(tool: &'static Tool) -> Self {
        Self {
            tool,
            path: vec![&tool.command],
            owed: None,
            given: Vec::new(),
            place: 0,
            only_words: false,
            line: false,
        }
    }

    pub fn tool(&self) -> &'static Tool {
        self.tool
    }

    /// The sub-command reached; the tool itself before any.
    pub fn command(&self) -> &'static Command {
        self.path.last().copied().unwrap_or(&self.tool.command)
    }

    /// The flag whose value has to be the next word.
    pub fn owes(&self) -> Option<FlagValue> {
        self.owed.filter(|o| o.least > 0).map(|o| (o.flag, o.value))
    }

    /// How many times a flag was given.
    pub fn times(&self, flag: &Flag) -> usize {
        self.given.iter().filter(|f| same(f, flag)).count()
    }

    /// Counts a flag that is further on in the line.
    pub fn give(&mut self, flag: &'static Flag) {
        self.given.push(flag);
    }

    /// The flags that can still be given: not those that are there already,
    /// unless they repeat, nor those that clash with one that is there.
    pub fn flags(&self) -> impl Iterator<Item = &'static Flag> + '_ {
        self.scope().filter(|flag| {
            (flag.repeat || self.times(flag) == 0)
                && !self.given.iter().any(|g| {
                    !same(g, flag)
                        && (g.excludes.iter().any(|n| flag.is(n))
                            || flag.excludes.iter().any(|n| g.is(n)))
                })
        })
    }

    /// Every flag that is valid here, given or not.
    pub fn scope(&self) -> impl Iterator<Item = &'static Flag> + '_ {
        let here = self.command();
        let above = self.path.iter().rev().skip(1).flat_map(|c| &c.flags);
        here.flags.iter().chain(above.filter(|f| f.global))
    }

    /// What can come in the next word.
    pub fn next(&self) -> Next {
        if self.line {
            return Next {
                line: true,
                ..Next::default()
            };
        }
        let mut next = Next {
            value: self.owed.map(|o| (o.flag, o.value)),
            open: true,
            ..Next::default()
        };
        if self.owes().is_some() {
            next.open = false;
            return next;
        }
        if self.commands_here() {
            next.commands = &self.command().commands;
        }
        next.arg = self.arg();
        next.line = next.arg.is_some_and(is_line);
        next.flags = self.flags_here();
        next
    }

    /// Takes a word and says what it is.
    pub fn word(&mut self, text: &str) -> Seen {
        let (seen, owed) = self.see(text);
        self.owed = owed;
        match &seen {
            Seen::Command(command) => {
                self.path.push(command);
                self.place = 0;
            }
            Seen::Flags(pieces) => {
                self.given
                    .extend(pieces.iter().filter_map(|p| match p.what {
                        What::Flag(flag) => Some(flag),
                        _ => None,
                    }));
            }
            Seen::Arg(_) | Seen::NotACommand | Seen::Extra => self.place += 1,
            Seen::End => self.only_words = true,
            Seen::Line => self.line = true,
            Seen::Value(..) => {}
        }
        seen
    }

    /// What the next word would be, without taking it.
    pub fn look(&self, text: &str) -> Seen {
        self.see(text).0
    }

    fn see(&self, text: &str) -> (Seen, Option<Owed>) {
        if self.line {
            return (Seen::Line, None);
        }
        if let Some(owed) = self.owed
            && !self.refuses(&owed, text)
        {
            let left = Some(Owed {
                least: owed.least.saturating_sub(1),
                most: owed.most.saturating_sub(1),
                ..owed
            });
            let left = left.filter(|o| o.most > 0);
            return (Seen::Value(owed.flag, owed.value), left);
        }
        if self.flags_here() {
            if text == "--" && self.tool.syntax.end {
                return (Seen::End, None);
            }
            if text.len() > 1
                && text.starts_with(['-', '+', '/'])
                && let Some((pieces, owed)) = self.flag_word(text)
            {
                return (Seen::Flags(pieces), owed);
            }
        }
        if self.commands_here()
            && let Some(command) = self.command().command(text)
        {
            return (Seen::Command(command), None);
        }
        let seen = match self.arg() {
            Some(arg) if is_line(arg) => Seen::Line,
            Some(arg) => Seen::Arg(arg),
            None if self.place == 0
                && !self.command().commands.is_empty()
                && self.tool.sure()
                && !text.contains(HOLE) =>
            {
                Seen::NotACommand
            }
            None => Seen::Extra,
        };
        (seen, None)
    }

    /// Whether a word cannot be the value that is owed.
    fn refuses(&self, owed: &Owed, text: &str) -> bool {
        if text.len() < 2 || !text.starts_with('-') || self.only_words {
            return false;
        }
        if owed.least == 0 {
            // `-5` can be a value; what looks like a flag ends the list.
            return self.flag_word(text).is_some();
        }
        // Most take what comes, whatever it looks like. These do not.
        matches!(self.tool.syntax.name, "argparse" | "clap")
            && matches!(self.find(text), Found::Yes(_))
    }

    fn arg(&self) -> Option<&'static Arg> {
        let args = &self.command().args;
        args.get(self.place)
            .or_else(|| args.last().filter(|a| a.repeat))
    }

    fn commands_here(&self) -> bool {
        let command = self.command();
        !command.commands.is_empty() && (self.place == 0 || self.place == command.args.len())
    }

    fn flags_here(&self) -> bool {
        !self.only_words && (self.tool.syntax.interleave || self.place == 0)
    }

    /// A flag by its name, exact or shortened as the tool allows.
    fn find(&self, name: &str) -> Found {
        let syntax = &self.tool.syntax;
        let bare = |name: &'_ str| -> usize { name.len() - name.trim_start_matches('-').len() };
        let equal = |known: &str| {
            known == name
                || (syntax.either_dash
                    && (1..3).contains(&bare(name))
                    && (1..3).contains(&bare(known))
                    && known.trim_start_matches('-') == name.trim_start_matches('-'))
        };
        if let Some(flag) = self
            .scope()
            .find(|f| f.names.iter().any(|known| equal(known)))
        {
            return Found::Yes(flag);
        }
        let long = name.len() > 2 && (name.starts_with("--") || syntax.either_dash);
        if !syntax.abbrev || !long {
            return Found::No;
        }
        let start = name.trim_start_matches('-');
        let mut like = self.scope().filter(|f| {
            f.names.iter().any(|known| {
                (known.starts_with("--") || syntax.either_dash)
                    && known.trim_start_matches('-').starts_with(start)
            })
        });
        match (like.next(), like.next()) {
            (Some(flag), None) => Found::Yes(flag),
            (Some(_), Some(_)) => Found::Several,
            _ => Found::No,
        }
    }

    /// Reads a word that starts like a flag. `None` when it is not one: `-5`.
    fn flag_word(&self, text: &str) -> Option<(Vec<Piece>, Option<Owed>)> {
        let syntax = &self.tool.syntax;
        let whole = |what| {
            vec![Piece {
                from: 0,
                to: text.len(),
                what,
            }]
        };
        let sign = text.find('=');
        let name = &text[..sign.unwrap_or(text.len())];
        let short = is_short(name);
        let splits = if short { syntax.short_eq } else { syntax.eq };

        let found = self.find(name);
        if sign.is_none()
            && let Found::Yes(flag) = found
        {
            return Some((whole(What::Flag(flag)), self.owed_by(flag, short)));
        }
        if let (Some(sign), Found::Yes(flag), true) = (sign, &found, splits) {
            return Some((self.with_sign(text, sign, flag), None));
        }
        if let Some(pieces) = self.scan_types(text) {
            return Some((pieces, None));
        }
        if let Some(read) = self.glued(text) {
            return Some(read);
        }
        if let Some(read) = self.cluster(text) {
            return Some(read);
        }

        let number = text[1..].starts_with(|c: char| c.is_ascii_digit() || c == '.')
            && text[1..].parse::<f64>().is_ok();
        if number || !text.starts_with('-') {
            return None;
        }
        let what = if self.tool.sure()
            && !name.contains(HOLE)
            && !matches!(found, Found::Several)
            && !matches!(
                name.trim_start_matches('-'),
                "" | "h" | "help" | "hh" | "version" | "V"
            )
            && !self.above(name)
        {
            What::Unknown
        } else {
            What::Maybe
        };
        let Some(sign) = sign.filter(|_| splits) else {
            return Some((whole(what), None));
        };
        let pieces = vec![
            piece(0, sign, what),
            piece(sign, sign + 1, What::Sign),
            piece(sign + 1, text.len(), What::Loose),
        ];
        Some((pieces, None))
    }

    /// A flag of the command above, which may or may not work here.
    fn above(&self, name: &str) -> bool {
        self.path.iter().any(|c| c.flag(name).is_some())
    }

    fn with_sign(&self, text: &str, sign: usize, flag: &'static Flag) -> Vec<Piece> {
        let value = match &flag.value {
            Some(value) if !matches!(value.sep, Sep::Glued | Sep::Space) => {
                What::Value(flag, value)
            }
            None if self.tool.syntax.bool_eq
                && matches!(&text[sign + 1..], "true" | "false" | "1" | "0" | "t" | "f") =>
            {
                What::Maybe
            }
            _ => What::Loose,
        };
        vec![
            piece(0, sign, What::Flag(flag)),
            piece(sign, sign + 1, What::Sign),
            piece(sign + 1, text.len(), value),
        ]
    }

    /// `-p80`, `-T4`, `-PS22,80`
    fn glued(&self, text: &str) -> Option<(Vec<Piece>, Option<Owed>)> {
        if text.starts_with("--") {
            return None;
        }
        let (name, flag, value) = self
            .scope()
            .filter_map(|flag| {
                let value = flag.value.as_deref()?;
                let sticks = |name: &str| match value.sep {
                    Sep::Glued => true,
                    Sep::Space | Sep::Equals => false,
                    Sep::Syntax => self.tool.syntax.short_glued && is_short(name),
                };
                let names = flag.names.iter().filter(|name| {
                    sticks(name) && text.starts_with(**name) && text.len() > name.len()
                });
                Some((names.max_by_key(|n| n.len())?, flag, value))
            })
            .max_by_key(|(name, ..)| name.len())?;
        // `-vv`, of a flag that is `-v` or `-v2`.
        let rest = &text[name.len()..];
        if value.optional && is_short(name) && rest.bytes().all(|b| name.as_bytes()[1] == b) {
            let pieces = (0..=rest.len()).map(|at| {
                let from = if at == 0 { 0 } else { at + 1 };
                piece(from, at + 2, What::Flag(flag))
            });
            return Some((pieces.collect(), None));
        }
        let pieces = vec![
            piece(0, name.len(), What::Flag(flag)),
            piece(name.len(), text.len(), What::Value(flag, value)),
        ];
        Some((pieces, None))
    }

    /// nmap's `-sCV` and `-PnE`.
    fn scan_types(&self, text: &str) -> Option<Vec<Piece>> {
        let family = text.get(..2).filter(|f| matches!(*f, "-s" | "-P"))?;
        if !self.tool.syntax.scan_types || text.len() < 4 {
            return None;
        }
        text[2..]
            .char_indices()
            .map(|(at, letter)| {
                let flag = self.scope().find(|f| f.is(&format!("{family}{letter}")))?;
                let from = if at == 0 { 0 } else { at + 2 };
                Some(piece(from, at + 2 + letter.len_utf8(), What::Flag(flag)))
            })
            .collect()
    }

    /// `-abc`, `-tlnp80`
    fn cluster(&self, text: &str) -> Option<(Vec<Piece>, Option<Owed>)> {
        let syntax = &self.tool.syntax;
        if !syntax.cluster || text.starts_with("--") || !text.starts_with('-') {
            return None;
        }
        let mut pieces = Vec::new();
        for (at, letter) in text.char_indices().skip(1) {
            let end = at + letter.len_utf8();
            let from = if at == 1 { 0 } else { at };
            let known = self.scope().find(|f| {
                f.names
                    .iter()
                    .any(|n| n.strip_prefix('-') == Some(&text[at..end]))
            });
            let Some(flag) = known else {
                // One unknown letter spoils it all, unless a variable follows.
                return None;
            };
            pieces.push(piece(from, end, What::Flag(flag)));
            let Some(value) = flag.value.as_deref() else {
                continue;
            };
            if end == text.len() {
                return Some((pieces, self.owed_by(flag, true)));
            }
            if value.optional && text[end..].starts_with(letter) {
                continue;
            }
            if !syntax.short_glued {
                return None;
            }
            let mut from = end;
            if syntax.short_eq && text[end..].starts_with('=') {
                pieces.push(piece(end, end + 1, What::Sign));
                from += 1;
            }
            pieces.push(piece(from, text.len(), What::Value(flag, value)));
            return Some((pieces, None));
        }
        Some((pieces, None))
    }

    /// Whether the value of a flag that was just typed is in the next word.
    fn owed_by(&self, flag: &'static Flag, short: bool) -> Option<Owed> {
        let value = flag.value.as_deref()?;
        let syntax = &self.tool.syntax;
        // Where a space joins them, it also does when the help only writes
        // `--script=<scripts>`; unless the flag works alone.
        let joins = match value.sep {
            Sep::Glued => false,
            Sep::Space => true,
            Sep::Equals => syntax.space && !value.optional,
            Sep::Syntax => syntax.space,
        };
        if !joins {
            return None;
        }
        let (least, most) = match value.words {
            Words::One => (1, 1),
            Words::Exactly(n) => (n, n),
            Words::Some => (1, usize::MAX),
            Words::Any => (0, usize::MAX),
        };
        if !value.optional {
            return Some(Owed {
                flag,
                value,
                least,
                most,
            });
        }
        let maybe = match syntax.name {
            "argparse" | "click" | "clap" | "single" | "optionparser" => true,
            // Only stuck to it, says getopt. A short one of a tool that takes
            // no arguments is most likely a help that writes `-h [TEXT]`.
            "getopt" => short && self.command().args.is_empty(),
            _ => false,
        };
        maybe.then_some(Owed {
            flag,
            value,
            least: 0,
            most,
        })
    }
}

fn piece(from: usize, to: usize, what: What) -> Piece {
    Piece { from, to, what }
}

fn same(a: &Flag, b: &Flag) -> bool {
    a.names == b.names
}

fn is_line(arg: &Arg) -> bool {
    arg.value.kind.name() == "command_line"
}

/// `-p`: one dash and one letter.
fn is_short(name: &str) -> bool {
    name.starts_with('-') && !name.starts_with("--") && name.chars().count() == 2
}
