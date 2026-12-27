//! From a word and the spec of its command to what can go there.

use crate::answer::{Answer, Group, Item, Set, Suffix, What};
use crate::request::{Request, Typed, cook};
use crate::values::Values;
use crate::world::World;
use nosh_line::prefix;
use nosh_spec::{Command, Flag, Lang, Piece, Reader, Seen, Sep, What as Is, find, fold};
use std::collections::BTreeSet;

pub fn offer(request: &Request, world: &dyn World) -> Answer {
    let mut answer = Answer::default();
    if let Some(prefix) = request.before.first().and_then(|n| prefix::find(&cook(n))) {
        let mut words: Vec<String> = request.before.iter().skip(1).map(|w| cook(w)).collect();
        // The word being typed can be the command, unless it is a flag.
        words.push(cook(&request.typed));
        if let Some(own) = prefix.own(&words) {
            answer.groups.push(line(own + 1));
            return answer;
        }
    }
    let Some(tool) = request.before.first().and_then(|name| find(&cook(name))) else {
        return answer;
    };
    let mut reader = Reader::new(tool);
    for (at, word) in request.before.iter().enumerate().skip(1) {
        if matches!(reader.word(&cook(word)), Seen::Line) {
            answer.groups.push(line(at));
            return answer;
        }
    }
    let typed = Typed::new(request);
    let further: Vec<&Flag> = request
        .after
        .iter()
        .filter_map(|word| match reader.look(&cook(word)) {
            Seen::Flags(pieces) => Some(pieces),
            _ => None,
        })
        .flatten()
        .filter_map(|piece| match piece.what {
            Is::Flag(flag) => Some(flag),
            _ => None,
        })
        .collect();
    for flag in further {
        reader.give(flag);
    }
    let mut offer = Offer {
        reader: &reader,
        lang: request.lang,
        typed: &typed,
        values: Values {
            request,
            world,
            typed: &typed,
        },
        answer,
    };
    offer.word();
    offer.answer
}

struct Offer<'a> {
    reader: &'a Reader,
    lang: Lang,
    typed: &'a Typed,
    values: Values<'a>,
    answer: Answer,
}

fn line(at: usize) -> Group {
    Group {
        what: What::Line(at),
        tag: "commands",
        title: String::new(),
    }
}

impl Offer<'_> {
    fn word(&mut self) {
        let next = self.reader.next();
        let text = self.typed.text.as_str();
        if let Some((flag, value)) = next.value.filter(|_| !next.open) {
            self.values
                .of(&mut self.answer, value, flag.text.get(self.lang), 0);
            return;
        }
        if next.flags && text.starts_with(['-', '+', '/']) && self.flag(text) {
            return;
        }
        if let Some((flag, value)) = next.value {
            self.values
                .of(&mut self.answer, value, flag.text.get(self.lang), 0);
        }
        self.commands(next.commands);
        if next.line {
            // The first word of the other command is this one.
            let at = self.values.request.before.len();
            self.answer.groups.push(line(at));
        } else if let Some(arg) = next.arg {
            self.values
                .of(&mut self.answer, &arg.value, arg.text.get(self.lang), 0);
        }
        let nothing = self
            .answer
            .groups
            .iter()
            .all(|g| matches!(g.what, What::Message));
        if nothing && next.flags && text.is_empty() {
            self.names("");
        }
    }

    fn commands(&mut self, commands: &[Command]) {
        if commands.is_empty() {
            return;
        }
        let items = commands
            .iter()
            .flat_map(|command| {
                let note = command.text.get(self.lang);
                std::iter::once(command.name)
                    .chain(command.aliases.iter().copied())
                    .map(move |name| Item::new(name, note))
            })
            .collect();
        self.answer.groups.push(Group {
            what: What::Matches(vec![Set::of(items)]),
            tag: "commands",
            title: self.say("subcomando", "sub-command").to_owned(),
        });
    }

    /// A word that starts like a flag. `false` when it is not one.
    fn flag(&mut self, text: &str) -> bool {
        let pieces = match self.reader.look(text) {
            Seen::Flags(pieces) => pieces,
            _ if text.len() > 1 => return false,
            _ => Vec::new(),
        };
        if let Some(piece) = pieces.last()
            && let Is::Value(flag, value) = piece.what
        {
            let title = flag.text.get(self.lang);
            self.values.of(&mut self.answer, value, title, piece.from);
            // `-pf` can be `-p f`, or the start of `-pfoo`.
            let signed = pieces.iter().any(|p| matches!(p.what, Is::Sign));
            if !signed && self.starts(text) {
                self.answer.groups.clear();
                self.answer.skip = 0;
                self.names(text);
            }
            return true;
        }
        if pieces.iter().any(|p| matches!(p.what, Is::Sign)) {
            return true;
        }
        // `-T` only takes its value stuck to it.
        if let [piece] = pieces.as_slice()
            && let Is::Flag(flag) = piece.what
            && let Some(value) = &flag.value
            && value.sep == Sep::Glued
            && !value.optional
        {
            let title = flag.text.get(self.lang);
            self.values.of(&mut self.answer, value, title, text.len());
            return true;
        }
        let whole = !pieces.is_empty() && pieces.iter().all(|p| matches!(p.what, Is::Flag(_)));
        if whole && pieces.len() > 1 && !self.starts(text) {
            self.letters(text, &pieces);
        } else {
            self.names(text);
        }
        true
    }

    /// Whether some flag begins like this, and goes on.
    fn starts(&self, text: &str) -> bool {
        self.reader
            .flags()
            .flat_map(|f| &f.names)
            .any(|n| n.len() > text.len() && n.starts_with(text))
    }

    /// The names of the flags: first those that have to be there, then the
    /// rest by their letters.
    fn names(&mut self, text: &str) {
        let syntax = self.reader.tool().syntax;
        // `--url` for who types two dashes to a tool of Go.
        let double = syntax.either_dash && text.starts_with("--");
        let mut rows: Vec<(bool, String, String, Suffix, &str)> = Vec::new();
        let mut seen = BTreeSet::new();
        for flag in self.reader.flags() {
            let first = flag.names.first().copied().unwrap_or_default();
            let key = fold(first.trim_start_matches(['-', '+', '/']));
            for name in &flag.names {
                let name = if double && !name.starts_with("--") {
                    format!("-{name}")
                } else {
                    (*name).to_owned()
                };
                // The old ones only answer to their name.
                if (flag.deprecated && !(text.len() > 2 && name.starts_with(text)))
                    || !seen.insert(name.clone())
                {
                    continue;
                }
                let note = flag.text.get(self.lang);
                rows.push((
                    !flag.required,
                    key.clone(),
                    name,
                    suffix(flag, syntax.space),
                    note,
                ));
            }
        }
        // Only what can match, unless zsh is told to match in other ways.
        let start = fold(text);
        if rows.iter().any(|r| fold(&r.2).starts_with(&start)) {
            rows.retain(|r| fold(&r.2).starts_with(&start));
        }
        rows.sort_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)));
        let mut sets: Vec<Set> = Vec::new();
        for (_, _, name, suffix, note) in rows {
            let item = Item::new(name, note);
            match sets.last_mut() {
                Some(set) if set.suffix == suffix => set.items.push(item),
                _ => sets.push(Set {
                    items: vec![item],
                    suffix,
                    ..Set::default()
                }),
            }
        }
        self.options(sets);
    }

    /// More letters for `-sk` or nmap's `-sC`.
    fn letters(&mut self, text: &str, given: &[Piece]) {
        let syntax = self.reader.tool().syntax;
        let family = if syntax.scan_types {
            text.get(..2)
        } else {
            Some("-")
        };
        let Some(family) = family else { return };
        let items = self
            .reader
            .flags()
            .filter(|flag| {
                let names = &flag.names;
                let same = |p: &Piece| matches!(p.what, Is::Flag(f) if f.names == *names);
                flag.repeat || !given.iter().any(same)
            })
            .flat_map(|flag| flag.names.iter().map(move |name| (flag, name)))
            .filter_map(|(flag, name)| {
                let letter = name.strip_prefix(family)?;
                (letter.chars().count() == 1 && letter != "-")
                    .then(|| Item::new(letter, flag.text.get(self.lang)))
            })
            .collect();
        self.answer.skip = self.typed.skip(text.len());
        self.options(vec![Set {
            items,
            suffix: Suffix::Nothing,
            ..Set::default()
        }]);
    }

    fn options(&mut self, sets: Vec<Set>) {
        self.answer.groups.push(Group {
            what: What::Matches(sets),
            tag: "options",
            title: self.say("opción", "option").to_owned(),
        });
    }

    fn say(&self, es: &'static str, en: &'static str) -> &'static str {
        match self.lang {
            Lang::Es => es,
            Lang::En => en,
        }
    }
}

/// What follows the name of a flag.
fn suffix(flag: &Flag, space: bool) -> Suffix {
    match &flag.value {
        Some(value) if value.sep == Sep::Glued => Suffix::Nothing,
        Some(value) if value.sep == Sep::Equals && (value.optional || !space) => Suffix::Sign('='),
        Some(_) if !space => Suffix::Sign('='),
        _ => Suffix::Space,
    }
}
