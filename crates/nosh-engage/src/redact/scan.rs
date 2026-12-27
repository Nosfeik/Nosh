//! Goes through a line, command by command, and asks what each word is.

use super::shape::{self, literal};
use super::{Found, Rules, tools};
use nosh_line::{Command, Cooked, ItemKind, Part, PartKind, RedirectKind, Role, Script};
use nosh_spec::{Builtin, Flag, Known, Oracle, Reader, Seen, Value, ValueKind, What};
use std::ops::Range;

type Ranges = Vec<Range<usize>>;

/// How deep a line inside a line is followed: `ssh x 'bash -c "..."'`.
const DEEP: usize = 4;

pub fn script(src: &str, script: &Script, rules: &Rules<'_>, depth: usize, found: &mut Vec<Found>) {
    let mut scan = Scan {
        src,
        script,
        rules,
        depth,
        found,
        tools: vec![String::new(); script.items.len()],
    };
    for command in &script.commands {
        scan.command(command);
    }
    for (first, second) in script.commands.iter().zip(script.commands.iter().skip(1)) {
        scan.piped(first, second);
    }
    scan.words();
}

/// Every place where one of these values is.
pub fn again(src: &str, script: &Script, values: &[String], found: &mut Vec<Found>) {
    for item in &script.items {
        match &item.kind {
            ItemKind::Word(word) => {
                parts_again(src, &word.parts, values, found);
                let cooked = word.cook(src);
                for value in values {
                    for (at, _) in cooked.text.match_indices(value.as_str()) {
                        let span = cooked.source(at, at + value.len());
                        found.push(Found {
                            start: span.start,
                            end: span.end,
                            value: value.clone(),
                        });
                    }
                }
            }
            ItemKind::HereDoc { .. } | ItemKind::Comment => {
                let text = item.span.of(src);
                for value in values {
                    for (at, _) in text.match_indices(value.as_str()) {
                        let start = item.span.start + at;
                        found.push(Found {
                            start,
                            end: start + value.len(),
                            value: value.clone(),
                        });
                    }
                }
            }
            _ => {}
        }
    }
}

fn parts_again(src: &str, parts: &[Part], values: &[String], found: &mut Vec<Found>) {
    for part in parts {
        match &part.kind {
            PartKind::Subst { script, .. } => again(src, script, values, found),
            PartKind::Double { parts, .. } => parts_again(src, parts, values, found),
            _ => {}
        }
    }
}

struct Scan<'a, 'r> {
    src: &'a str,
    script: &'a Script,
    rules: &'a Rules<'r>,
    depth: usize,
    found: &'a mut Vec<Found>,
    /// The command each word is an argument of.
    tools: Vec<String>,
}

/// An argument of a command.
struct Arg {
    item: usize,
    role: Role,
    cooked: Cooked,
}

/// What the next word is, when the word before says it.
#[derive(Clone, Copy)]
enum Next {
    Secret,
    /// Of an option nosh guesses by its name: another option is not its value.
    Guess,
    Pair,
    Hash,
}

impl Scan<'_, '_> {
    fn cook(&self, item: usize) -> Cooked {
        self.script
            .items
            .get(item)
            .and_then(|i| i.word())
            .map(|w| w.cook(self.src))
            .unwrap_or_default()
    }

    fn push(&mut self, cooked: &Cooked, ranges: Ranges) {
        for range in ranges {
            let span = cooked.source(range.start, range.end);
            self.found.push(Found {
                start: span.start,
                end: span.end,
                value: cooked.text[range].to_owned(),
            });
        }
    }

    /// What can be told of every word, wherever it is, and of what is not one.
    fn words(&mut self) {
        for at in 0..self.script.items.len() {
            let item = &self.script.items[at];
            match &item.kind {
                ItemKind::Word(word) => {
                    self.inside(&word.parts);
                    let cooked = word.cook(self.src);
                    let tool = std::mem::take(&mut self.tools[at]);
                    let dice = !tools::has_names_of_its_own(&tool) && !self.is_file(&cooked.text);
                    let ranges = shape::all(&cooked.text, self.rules.hashes, dice);
                    self.push(&cooked, ranges);
                    let line = cooked.text.contains(char::is_whitespace);
                    if line && self.depth < DEEP && tools::runs_text(&tool) {
                        self.line(&cooked);
                    }
                }
                ItemKind::Arith { inner, .. } => self.inside(inner),
                ItemKind::HereDoc { .. } | ItemKind::Comment => {
                    let from = item.span.start;
                    let text = item.span.of(self.src);
                    for range in shape::all(text, self.rules.hashes, true) {
                        if variable(&text[range.clone()]) {
                            continue;
                        }
                        self.found.push(Found {
                            start: from + range.start,
                            end: from + range.end,
                            value: text[range].to_owned(),
                        });
                    }
                }
                _ => {}
            }
        }
    }

    /// The lines inside `$(...)`.
    fn inside(&mut self, parts: &[Part]) {
        for part in parts {
            match &part.kind {
                PartKind::Subst { script: inner, .. } if self.depth < DEEP => {
                    script(self.src, inner, self.rules, self.depth + 1, self.found);
                }
                PartKind::Double { parts, .. } => self.inside(parts),
                PartKind::Param { inner, .. } | PartKind::Arith { inner, .. } => self.inside(inner),
                _ => {}
            }
        }
    }

    /// A word that is a line for another shell: `ssh x 'mysql -pSecret'`.
    fn line(&mut self, cooked: &Cooked) {
        let inner = nosh_line::parse(&cooked.text, self.rules.options);
        let mut found = Vec::new();
        script(&cooked.text, &inner, self.rules, self.depth + 1, &mut found);
        for one in found {
            let span = cooked.source(one.start, one.end);
            self.found.push(Found {
                start: span.start,
                end: span.end,
                ..one
            });
        }
    }

    fn command(&mut self, command: &Command) {
        let own = command.prefixes.iter().flat_map(|p| &p.args);
        for item in command.assigns.iter().chain(own) {
            if self.script.items[*item].role == Role::Assign {
                let cooked = self.cook(*item);
                let ranges = self.assign(&cooked.text);
                self.push(&cooked, ranges);
            }
        }
        let Some(name) = command.name else { return };
        let name = self.cook(name).text;
        let args: Vec<Arg> = command
            .args
            .iter()
            .map(|item| Arg {
                item: *item,
                role: self.script.items[*item].role,
                cooked: self.cook(*item),
            })
            .collect();
        let (name, before) = self.behind(name);
        self.arguments(&name, &before, &args);
        self.here_string(command);
    }

    /// The command an alias stands for, and the words it already has.
    fn behind(&self, name: String) -> (String, Vec<String>) {
        let Some(text) = self.rules.aliases.alias(&name) else {
            return (name, Vec::new());
        };
        let script = nosh_line::parse(text, self.rules.options);
        let cook = |item: &usize| {
            let word = script.items.get(*item).and_then(|i| i.word());
            word.map(|w| w.cook(text).text).unwrap_or_default()
        };
        match script.commands.last() {
            Some(command) if command.name.is_some() => (
                command.name.as_ref().map(cook).unwrap_or_default(),
                command.args.iter().map(cook).collect(),
            ),
            _ => (name, Vec::new()),
        }
    }

    /// `NAME=value`
    fn assign(&self, text: &str) -> Ranges {
        let Some((name, value)) = text.split_once('=') else {
            return Vec::new();
        };
        let name = name.trim_end_matches('+');
        let number = value.len() < 4 && value.bytes().all(|b| b.is_ascii_digit());
        if !shape::secret_name(name) || number || self.is_file(value) || shape::file_name(value) {
            return Vec::new();
        }
        literal(value, text.len() - value.len())
    }

    fn is_file(&self, text: &str) -> bool {
        !text.is_empty() && !text.contains(nosh_line::HOLE) && (self.rules.file)(text)
    }

    fn arguments(&mut self, name: &str, before: &[String], args: &[Arg]) {
        let tool = name.rsplit('/').next().unwrap_or(name);
        let texts: Vec<&str> = args.iter().map(|a| a.cooked.text.as_str()).collect();
        if let Some(at) = tools::runs_another(tool, &texts) {
            // `python3 psexec.py ...`, `nosh log keep nxc ...`
            self.arguments(texts[at], &[], &args[at + 1..]);
            return;
        }
        let mut reader = nosh_spec::find(name).map(Reader::new);
        if let Some(reader) = &mut reader {
            for word in before {
                reader.word(word);
            }
        }
        let extra = tools::find(tool);
        let first = args.first().map_or("", |a| a.cooked.text.as_str());
        let login = matches!(tool, "docker" | "podman") && first == "login";
        let mut next: Option<Next> = None;
        for (at, arg) in args.iter().enumerate() {
            let text = arg.cooked.text.as_str();
            if let Some(owner) = self.tools.get_mut(arg.item) {
                tool.clone_into(owner);
            }
            // `docker exec -it kali nxc smb x -p ...`, `ssh root@x mysql ...`
            let another = tools::runs_text(tool) && next.is_none() && is_a_tool(text);
            if another {
                self.arguments(text, &[], &args[at + 1..]);
                return;
            }
            let mut ranges = Vec::new();
            if arg.role == Role::Assign {
                ranges.extend(self.assign(text));
            }
            match next.take() {
                Some(Next::Guess) if text.starts_with('-') => {}
                Some(Next::Guess) if shape::file_name(text) => {}
                Some(_) if self.is_file(text) || shape::list_name(text) => {}
                Some(Next::Secret | Next::Guess) => ranges.extend(literal(text, 0)),
                Some(Next::Pair) => ranges.extend(pair(text)),
                Some(Next::Hash) if self.rules.hashes => ranges.extend(literal(text, 0)),
                Some(Next::Hash) | None => {}
            }
            // What the spec says of this word; if it says nothing, its name.
            let mut unknown = reader.is_none();
            if let Some(reader) = &mut reader {
                match reader.word(text) {
                    Seen::Flags(pieces) => {
                        for piece in pieces {
                            let part = &text[piece.from..piece.to];
                            match piece.what {
                                What::Value(flag, value) => {
                                    let found = self.value(part, value, Some(flag));
                                    ranges.extend(moved(found, piece.from));
                                }
                                What::Unknown | What::Maybe => unknown = true,
                                _ => {}
                            }
                        }
                    }
                    Seen::Value(flag, value) => {
                        ranges.extend(self.value(text, value, Some(flag)));
                    }
                    Seen::Arg(arg) => ranges.extend(self.value(text, &arg.value, None)),
                    Seen::Line => {
                        self.push(&arg.cooked, ranges);
                        self.arguments(text, &[], &args[at + 1..]);
                        return;
                    }
                    _ => {}
                }
            }
            if unknown {
                next = self.guess(tool, text, &mut ranges);
            }
            if let Some(extra) = extra {
                let (more, after) = self.extra(extra, text);
                ranges.extend(more);
                next = next.or(after);
            }
            if login && text == "-p" {
                next = Some(Next::Secret);
            }
            let before = |n: usize| {
                at.checked_sub(n)
                    .and_then(|i| args.get(i))
                    .map_or("", |a| a.cooked.text.as_str())
            };
            // `aws configure set aws_secret_access_key x`, and the extras of
            // an Android intent: `--es token x`.
            let named = tools::takes_pairs(tool) || matches!(before(2), "--es" | "-e" | "--esa");
            let last = at + 1 == args.len()
                && ((tool == "kerbrute" && args.iter().any(|a| a.cooked.text == "passwordspray"))
                    || (tool == "htpasswd" && option_letter(args, 'b')));
            let name = before(1).trim_start_matches('-');
            if (named && !name.contains('=') && shape::secret_name(name)) || last {
                ranges.extend(literal(text, 0));
            }
            if tools::cracks(tool) && !self.is_file(text) {
                ranges.extend(shape::cracked(text));
                if self.rules.hashes {
                    ranges.extend(shape::hash(text));
                }
            }
            self.push(&arg.cooked, ranges);
        }
    }

    /// What the spec says a value is.
    fn value(&self, text: &str, value: &Value, flag: Option<&Flag>) -> Ranges {
        let kinds = || std::iter::once(value.kind).chain(value.or.iter().copied());
        if self.is_file(text) || (kinds().any(|k| !k.path().is_empty()) && shape::file_name(text)) {
            return Vec::new();
        }
        for kind in kinds() {
            let ranges = match kind.name() {
                // `-p passwords.txt` is a list, there or not.
                "password" | "token" | "aeskey" | "cookie" if shape::list_name(text) => Vec::new(),
                "password" => phrase(text),
                "token" | "aeskey" | "cookie" => literal(text, 0),
                "credential" => pair(text),
                // Many specs call the one of impacket a target.
                "identity" | "target" | "host" => shape::login(text, true),
                "nthash" if self.rules.hashes => literal(text, 0),
                "hash" | "hashfile" if self.rules.hashes => shape::hash(text),
                "header" => shape::header(text),
                "user" if text.contains('%') => pair(text),
                // A spec that nobody has reviewed says "text" of a password.
                "text" | "file" | "outfile" => self.called(text, value, flag),
                _ => Vec::new(),
            };
            if !ranges.is_empty() {
                return ranges;
            }
        }
        Vec::new()
    }

    /// By the name of the option, and what its help calls the value.
    fn called(&self, text: &str, value: &Value, flag: Option<&Flag>) -> Ranges {
        let names = || {
            let options = flag.into_iter().flat_map(|f| f.names.iter().copied());
            options
                .map(|n| n.trim_start_matches('-'))
                .chain([value.name])
                .filter(|n| n.len() > 3)
        };
        if shape::file_name(text) {
            Vec::new()
        } else if names().any(shape::secret_name) {
            literal(text, 0)
        } else if self.rules.hashes && names().any(|n| n.to_ascii_lowercase().contains("hash")) {
            shape::hash(text)
        } else {
            Vec::new()
        }
    }

    /// An option no spec knows, by its name: `--api-key x`, `-password=x`.
    fn guess(&self, tool: &str, text: &str, ranges: &mut Ranges) -> Option<Next> {
        if !text.starts_with('-') {
            return None;
        }
        let known = |option: &str| match Builtin.option(tool, &[], option) {
            Known::Yes(info) => match info.value {
                Some(ValueKind::Password) => Some(Next::Secret),
                Some(ValueKind::Hash) => Some(Next::Hash),
                _ => None,
            },
            _ => None,
        };
        let name = |option: &str| {
            let bare = option.trim_start_matches('-');
            bare.len() > 3 && shape::secret_name(bare)
        };
        if let Some((option, value)) = text.split_once('=') {
            if name(option) && !self.is_file(value) && !shape::file_name(value) {
                ranges.extend(literal(value, text.len() - value.len()));
            }
            return None;
        }
        known(text).or_else(|| name(text).then_some(Next::Guess))
    }

    fn extra(&self, extra: &tools::Extra, text: &str) -> (Ranges, Option<Next>) {
        let after = |list: &[&str]| {
            list.iter()
                .find_map(|p| text.strip_prefix(p))
                .filter(|rest| !rest.is_empty())
                .map(|rest| text.len() - rest.len())
        };
        if let Some(from) = after(extra.glued) {
            return (literal(&text[from..], from), None);
        }
        if let Some(from) = after(extra.hash).filter(|_| self.rules.hashes) {
            return (literal(&text[from..], from), None);
        }
        let next = if extra.next.contains(&text) {
            Some(Next::Secret)
        } else if extra.pair.contains(&text) {
            Some(Next::Pair)
        } else if extra.hash.contains(&text) {
            Some(Next::Hash)
        } else {
            None
        };
        (Vec::new(), next)
    }

    /// `echo secret | sudo -S id`: what is written for a command that reads a
    /// password.
    fn piped(&mut self, first: &Command, second: &Command) {
        let writes = first
            .name
            .is_some_and(|n| matches!(self.cook(n).text.as_str(), "echo" | "print" | "printf"));
        if !(writes && first.piped_out && second.piped_in) {
            return;
        }
        let Some(is) = self.reads(second) else { return };
        for item in first.args.clone() {
            let cooked = self.cook(item);
            let form = cooked.text.starts_with('-') || cooked.text.contains("%s");
            if !form {
                let ranges = secret(&cooked.text, is);
                self.push(&cooked, ranges);
            }
        }
    }

    /// The same with `<<<`.
    fn here_string(&mut self, command: &Command) {
        let Some(is) = self.reads(command) else {
            return;
        };
        for sign in &command.redirects {
            let here = matches!(
                &self.script.items[*sign].kind,
                ItemKind::Redirect(r) if r.kind == RedirectKind::HereString
            );
            if here {
                let cooked = self.cook(sign + 1);
                let ranges = secret(&cooked.text, is);
                self.push(&cooked, ranges);
            }
        }
    }

    /// What a command reads from its input, when that is a password.
    fn reads(&self, command: &Command) -> Option<Next> {
        let text = |item: &usize| self.cook(*item).text;
        let sudo = command.prefixes.iter().any(|p| {
            text(&p.word) == "sudo"
                && p.args.iter().map(text).any(|a| {
                    a == "--stdin"
                        || (a.starts_with('-') && !a.starts_with("--") && a.contains('S'))
                })
        });
        if sudo {
            return Some(Next::Secret);
        }
        let name = command.name.as_ref().map(text).unwrap_or_default();
        let has = |options: &[&str]| {
            command
                .args
                .iter()
                .map(text)
                .any(|a| options.contains(&a.as_str()))
        };
        match name.rsplit('/').next().unwrap_or_default() {
            "chpasswd" => Some(Next::Pair),
            "su" | "kinit" | "cryptsetup" => Some(Next::Secret),
            "passwd" | "docker" | "podman" | "gpg" | "smbpasswd" | "ssh-add" | "helm" => {
                has(&["--stdin", "--password-stdin", "--passphrase-fd", "-s"])
                    .then_some(Next::Secret)
            }
            _ => None,
        }
    }
}

/// A password, or where it is: `pass:secret`, `env:NAME`, `file:path`, as
/// openssl and the Android tools take it.
fn phrase(text: &str) -> Ranges {
    match text.split_once(':') {
        Some(("pass", value)) => literal(value, 5),
        Some(("env" | "file" | "fd", _)) => Vec::new(),
        None if text == "stdin" => Vec::new(),
        _ => literal(text, 0),
    }
}

/// Whether nosh knows a tool by that name.
fn is_a_tool(name: &str) -> bool {
    let by_hand = |option| Builtin.option(name, &[], option) != Known::Maybe;
    nosh_spec::find(name).is_some()
        || tools::find(name).is_some()
        || ["-p", "-u", "-U"].into_iter().any(by_hand)
}

/// `$NAME` or `${NAME}`, in a text that was not read as the shell reads it.
fn variable(text: &str) -> bool {
    text.strip_prefix('$').is_some_and(|name| {
        let name = name.trim_matches(['{', '}']);
        !name.is_empty() && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
}

fn secret(text: &str, is: Next) -> Ranges {
    match is {
        Next::Pair => pair(text),
        _ => literal(text, 0),
    }
}

/// `user:password`, `user%password`, and lftp's `user,password`.
fn pair(text: &str) -> Ranges {
    let found = shape::pair(text);
    match text.split_once(',') {
        Some((user, password)) if found.is_empty() && !password.is_empty() => {
            literal(password, user.len() + 1)
        }
        _ => found,
    }
}

fn moved(ranges: Ranges, by: usize) -> Ranges {
    ranges
        .into_iter()
        .map(|r| r.start + by..r.end + by)
        .collect()
}

/// Whether one of the short options is there, alone or with others: `-nb`.
fn option_letter(args: &[Arg], letter: char) -> bool {
    args.iter()
        .map(|a| a.cooked.text.as_str())
        .any(|t| t.starts_with('-') && !t.starts_with("--") && t.contains(letter))
}
