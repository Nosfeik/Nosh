//! Commands and their arguments: what a tool's spec says of each word, and
//! without a spec, what is commonly known of it.

use crate::classify::hash;
use crate::habits;
use crate::inside::{self, Opens};
use crate::paint::{Hint, Painter, Reads};
use crate::regions::Kind;
use crate::world::Named;
use nosh_line::{Command, Cooked, HOLE, Prefix, Role, Script, Word};
use nosh_spec::{Known, Reader, Seen, Value, ValueKind, What};

/// Where `sudo` looks and a user does not: `/usr/sbin` is not in the `PATH` of
/// a user of Debian or Kali.
const SBIN: &[&str] = &["/usr/sbin", "/sbin", "/usr/local/sbin"];

/// How the name of a command is looked up.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lookup {
    /// The shell does: aliases, functions, builtins, programs.
    Shell,
    /// The shell too, but it is late for aliases: `noglob ll`.
    NoAlias,
    /// `builtin`
    Builtin,
    /// Another program does (`xargs`): only programs.
    Program,
    /// `sudo` does, which has its own folders.
    Root,
}

/// The tool behind a name.
pub(crate) struct Tool {
    /// Without its folder; empty when it cannot be told.
    pub name: String,
    /// The words that its alias adds.
    pub before: Vec<String>,
    /// It is that program and not a function with its name.
    pub sure: bool,
}

/// The protocols of nxc: its first word is always one.
const PROTOCOLS: &[&str] = &[
    "ftp", "ldap", "mssql", "nfs", "rdp", "smb", "ssh", "vnc", "winrm", "wmi",
];

fn is_nxc(tool: &str) -> bool {
    matches!(tool, "nxc" | "netexec" | "crackmapexec" | "cme")
}

/// What the whole command says of its values.
struct Context<'t> {
    tool: &'t str,
    digest: Option<Kind>,
    keywords: Vec<String>,
    /// It is the tool that its name says.
    sure: bool,
    /// Its spec was taken from the text of a help and nobody has read it: good
    /// to know what is what, not to say that something is wrong.
    draft: bool,
}

impl Context<'_> {
    fn hint(&self) -> Hint<'_> {
        Hint {
            tool: self.tool,
            digest: self.digest,
            keywords: &self.keywords,
            ..Hint::new(ValueKind::Any)
        }
    }
}

fn is_draft(reader: &Reader) -> bool {
    !reader.tool().sure()
}

/// An argument, ready to be read.
struct Argument<'s> {
    /// Its place among the items of the script.
    index: usize,
    word: &'s Word,
    cooked: Cooked,
}

impl Painter<'_> {
    pub(crate) fn command(&mut self, command: &Command, script: &Script) {
        let word = |index: usize| script.items.get(index).and_then(|i| i.word());
        let mut lookup = Lookup::Shell;
        let mut keywords = Vec::new();
        for prefix in &command.prefixes {
            let Some(name) = word(prefix.word) else {
                continue;
            };
            let text = name.cook(self.line).text;
            let named = self.command_name(name, &text, lookup, "prefix");
            let alias = self.world.alias(&text).filter(|_| self.is_ours());
            let spec = alias.map_or(text.as_str(), |a| {
                a.split_ascii_whitespace().next().unwrap_or_default()
            });
            self.prefix_values(prefix, spec, script, &mut keywords);
            // `alias sudo='sudo '`: the blank at the end asks for the next
            // word to be looked up as an alias too.
            let passes = alias.is_some_and(|a| a.ends_with(' ')) || named == Some(Named::Function);
            if !passes {
                // As zsh 5.9 does it, asked one by one.
                lookup = match spec {
                    "time" | "nocorrect" | "coproc" => lookup,
                    "sudo" | "doas" | "pkexec" => Lookup::Root,
                    _ if lookup == Lookup::Root => Lookup::Root,
                    "noglob" | "exec" if lookup == Lookup::Shell => Lookup::NoAlias,
                    "builtin" => Lookup::Builtin,
                    _ => Lookup::Program,
                };
            }
        }
        let Some(name) = command.name else {
            return;
        };
        let runs = self.run(name, &command.args, script, lookup, keywords);
        // What does not run changes nothing for what comes after it.
        let Some(name) = word(name).filter(|_| runs) else {
            return;
        };
        let tool = self.tool(&name.cook(self.line).text, lookup);
        self.learn_from(command, script, &tool.name);
        // Where it goes, for `cd`; nobody else is asked.
        let known = if matches!(tool.name.as_str(), "cd" | "pushd" | "chdir") {
            command
                .args
                .iter()
                .filter_map(|i| word(*i))
                .map(|w| w.cook(self.line))
                .find(|c| c.text == "-" || !c.text.starts_with('-'))
                .map(|c| self.expand(&c, 0))
        } else {
            None
        };
        self.place
            .after(self.world, &tool.name, known.as_ref().map(|k| k.as_deref()));
        // A function can do anything to the shell.
        if !tool.sure {
            self.place.sourced = true;
            self.place.wrote();
        }
    }

    /// Paints a command given by the places of its words: the name and the
    /// arguments. `false` when there is no such command.
    pub(crate) fn run(
        &mut self,
        name: usize,
        arguments: &[usize],
        script: &Script,
        lookup: Lookup,
        keywords: Vec<String>,
    ) -> bool {
        let Some(word) = script.items.get(name).and_then(|i| i.word()) else {
            return false;
        };
        let text = word.cook(self.line).text;
        // `watch 'ls | wc'`: the whole line in one word.
        if matches!(lookup, Lookup::Program | Lookup::Root) && text.contains([' ', '|', ';']) {
            self.line_in_word(word, 0, Reads::Another, false);
            return true;
        }
        let named = self.command_name(word, &text, lookup, "command");
        let tool = self.tool(&text, lookup);
        self.arguments(arguments, script, &tool, keywords);
        named != Some(Named::Nothing) || self.may_come(&text)
    }

    /// Paints the name of a command, and says what it is when it can.
    fn command_name(
        &mut self,
        word: &Word,
        text: &str,
        lookup: Lookup,
        base: Kind,
    ) -> Option<Named> {
        if text.contains(HOLE) {
            return None;
        }
        let named = self.named(text, lookup);
        let kind = match named {
            None => base,
            // The prefixes look the same however they are found.
            Some(Named::Nothing) if matches!(text, "time" | "coproc" | "nocorrect" | "noglob") => {
                base
            }
            Some(Named::Nothing) if self.writing(word.span) => "command.partial",
            Some(Named::Nothing) if self.may_come(text) => "command.partial",
            Some(Named::Nothing) if has_glob(word) => return named,
            Some(Named::Nothing) => "command.unknown",
            Some(_) if base == "prefix" => base,
            Some(Named::Alias) => "command.alias",
            Some(Named::Builtin) => "command.builtin",
            Some(Named::Function) => "command.function",
            Some(Named::Program) => "command",
        };
        self.regions.paint(word.span, kind);
        named
    }

    /// Whether a command that is not there may be when its turn comes.
    fn may_come(&self, name: &str) -> bool {
        self.place.installed || (name.contains('/') && self.place.may_appear())
    }

    /// What a name is here; `None` where nobody can say.
    fn named(&self, name: &str, lookup: Lookup) -> Option<Named> {
        if self.place.is_elsewhere() {
            return None;
        }
        let place = if name.contains('/') || name.starts_with('~') {
            self.place.locate(name)?
        } else {
            name.to_owned()
        };
        let of_shell = matches!(lookup, Lookup::Shell | Lookup::NoAlias);
        if self.reads == Reads::Ours && of_shell {
            if self.place.functions.iter().any(|f| f == name) {
                return Some(Named::Function);
            }
            match self.world.named(&place) {
                // What the alias hides is all there is.
                Named::Alias if lookup == Lookup::NoAlias => {}
                named => return Some(named),
            }
        }
        if (of_shell || lookup == Lookup::Builtin) && inside::is_builtin_of_sh(name) {
            return Some(Named::Builtin);
        }
        if lookup == Lookup::Builtin {
            // Most of zsh's own are not in that list: ask for them by name.
            let named = self.world.named(name);
            return Some(match named {
                Named::Builtin | Named::Alias | Named::Function => Named::Builtin,
                _ => Named::Nothing,
            });
        }
        let found = self.world.is_program(&place)
            || (lookup == Lookup::Root
                && !name.contains('/')
                && SBIN
                    .iter()
                    .any(|dir| self.world.is_program(&format!("{dir}/{name}"))));
        Some(if found {
            Named::Program
        } else {
            Named::Nothing
        })
    }

    /// Follows the aliases to the program that runs in the end.
    pub(crate) fn tool(&self, text: &str, lookup: Lookup) -> Tool {
        let mut name = text;
        let mut before: Vec<String> = Vec::new();
        let ours = self.is_ours() && lookup == Lookup::Shell;
        let functions = self.is_ours() && matches!(lookup, Lookup::Shell | Lookup::NoAlias);
        let mut sure = true;
        for _ in 0..8 {
            let Some(value) = self.world.alias(name).filter(|_| ours) else {
                break;
            };
            // More than one command: nobody knows where the arguments go.
            if value.contains(['|', ';', '&', '$', '`', '(', '<', '>', '\n']) {
                return Tool {
                    name: String::new(),
                    before: Vec::new(),
                    sure: false,
                };
            }
            let mut words = after_prefixes(value);
            let Some(first) = words.next() else { break };
            let mut rest: Vec<String> = words
                .map(|w| w.trim_matches(['\'', '"']).to_owned())
                .collect();
            rest.append(&mut before);
            before = rest;
            let same = first == name;
            name = first;
            if same {
                break;
            }
        }
        if functions
            && (self.world.named(name) == Named::Function
                || self.place.functions.iter().any(|f| f == name))
        {
            sure = false;
        }
        Tool {
            name: name.rsplit('/').next().unwrap_or_default().to_owned(),
            before,
            sure,
        }
    }

    /// The options of `sudo`, `timeout` and their kin, and their values.
    fn prefix_values(
        &mut self,
        prefix: &Prefix,
        name: &str,
        script: &Script,
        keywords: &mut Vec<String>,
    ) {
        let spec = nosh_line::prefix::find(name);
        let mut option: Option<String> = None;
        for index in &prefix.args {
            let Some(word) = script.items.get(*index).and_then(|i| i.word()) else {
                continue;
            };
            let cooked = word.cook(self.line);
            if let Some(option) = option.take() {
                // `xargs -I {}`: the sign that the arguments go in place of.
                if name == "xargs" && option == "-I" {
                    self.regions.paint(word.span, "placeholder");
                    keywords.push(cooked.text);
                    continue;
                }
                let hint = Hint {
                    option: Some(&option),
                    tool: name,
                    ..Hint::new(habits::prefix_value(name, &option))
                };
                self.classify(&cooked, 0, hint);
            } else if cooked.text.starts_with('-') && cooked.text.len() > 1 {
                if name == "xargs"
                    && let Some(sign) = cooked.text.strip_prefix("-I").filter(|s| !s.is_empty())
                {
                    self.regions
                        .paint(cooked.source(2, cooked.text.len()), "placeholder");
                    keywords.push(sign.to_owned());
                }
                if spec.is_some_and(|s| s.valued.contains(&cooked.text.as_str())) {
                    option = Some(cooked.text);
                }
            } else {
                self.classify(&cooked, 0, Hint::new(habits::prefix_value(name, "")));
            }
        }
    }

    fn arguments(&mut self, items: &[usize], script: &Script, tool: &Tool, keywords: Vec<String>) {
        let words: Vec<Argument<'_>> = items
            .iter()
            .filter_map(|index| {
                let item = script.items.get(*index)?;
                let word = item.word()?;
                if item.role == Role::Assign {
                    if tool.name == "alias" {
                        self.alias_value(word, items, script);
                    }
                    return None;
                }
                Some(Argument {
                    index: *index,
                    word,
                    cooked: word.cook(self.line),
                })
            })
            .collect();
        let mut context = Context {
            tool: &tool.name,
            draft: false,
            digest: digest_of(&tool.name, &words),
            keywords: keywords_of(&tool.name, &words, keywords),
            sure: tool.sure && !self.place.is_elsewhere(),
        };
        // A shell and its `-c`; and the commands that run what follows.
        let mut opens = Opens::new(&tool.name);
        // A draft of a spec, taken from the text of a help and that nobody
        // has read: what is known by heart goes first.
        let mut reader = self
            .oracle
            .reader(&tool.name)
            .filter(|r| !(opens.is_shell() || (is_draft(r) && habits::find(&tool.name).is_some())));
        if let Some(reader) = &mut reader {
            context.draft = is_draft(reader);
            for word in &tool.before {
                reader.word(word);
            }
        }
        let mut plain = Plain::new(&tool.name, &tool.before);
        let has = |name: &str| words.iter().any(|w| w.cooked.text == name);
        plain.logs_in = plain.habit.is_none() && has("-u") && has("-p");
        let mut at = 0;
        while let Some(argument) = words.get(at) {
            let text = argument.cooked.text.as_str();
            if self.is_ours() && self.world.is_global_alias(text) {
                self.regions.paint(argument.word.span, "command.alias");
                at += 1;
                continue;
            }
            // `python3 secretsdump.py`: from here on it is that tool.
            if habits::is_interpreter(&tool.name) && !text.starts_with('-') && plain.owed.is_none()
            {
                let name = text.rsplit('/').next().unwrap_or(text);
                if plain.words.is_empty() && self.oracle.reader(name).is_some() {
                    self.with_habits(argument, &mut plain, &context);
                    let rest: Vec<usize> = words[at + 1..].iter().map(|w| w.index).collect();
                    let script_tool = Tool {
                        name: name.to_owned(),
                        before: Vec::new(),
                        sure: tool.sure,
                    };
                    self.arguments(&rest, script, &script_tool, context.keywords);
                    return;
                }
            }
            // `find -exec`, `ssh host ls`, `docker exec web id`.
            if let Some(found) = opens.see(text) {
                let rest: Vec<usize> = words[at..].iter().map(|w| w.index).collect();
                at += self.line_in_words(&rest, script, found);
                continue;
            }
            let more = match &mut reader {
                Some(reader) => self.with_spec(argument, reader, &context),
                None => {
                    self.with_habits(argument, &mut plain, &context);
                    true
                }
            };
            if opens.holds_line(text) {
                self.line_in_word(argument.word, 0, opens.reads(), false);
            }
            if !more {
                // The spec says that from here on it is another command.
                let away = matches!(tool.name.as_str(), "adb" | "objection");
                let rest: Vec<usize> = words[at..].iter().map(|w| w.index).collect();
                self.line_in_words(&rest, script, inside::Found::rest(away));
                break;
            }
            self.fade_quotes(&argument.word.parts);
            at += 1;
        }
        let owes = match &reader {
            Some(reader) => reader.owes().is_some(),
            None => plain.owed.is_some() && !plain.guessed,
        };
        if owes
            && context.sure
            && !context.draft
            && let Some(last) = words.last()
        {
            self.unfinished(last, script);
        }
    }

    /// The last option waits for a value that does not come. While the cursor
    /// is after it, it may still come.
    fn unfinished(&mut self, last: &Argument<'_>, script: &Script) {
        let span = last.word.span;
        let next = script
            .items
            .get(last.index + 1)
            .map_or(self.line.len(), |i| i.span.start);
        let here = span.start <= self.cursor && self.cursor <= next;
        if !here && last.cooked.text.starts_with('-') {
            self.regions.paint(span, "option.unfinished");
        }
    }

    /// Paints a word as the spec of its tool reads it. `false` when the rest
    /// is another command.
    fn with_spec(
        &mut self,
        argument: &Argument<'_>,
        reader: &mut Reader,
        context: &Context<'_>,
    ) -> bool {
        let cooked = &argument.cooked;
        let text = cooked.text.as_str();
        let span = argument.word.span;
        let wrong = context.sure && !self.writing(span);
        let base = context.hint();
        match reader.word(text) {
            Seen::Command(_) => self.regions.paint(span, "subcommand"),
            Seen::NotACommand if wrong => self.regions.paint(span, "subcommand.unknown"),
            Seen::End => self.regions.paint(span, "option"),
            Seen::Line => return false,
            Seen::Value(flag, value) => {
                let hint = Hint {
                    option: flag.names.first().copied(),
                    ..base
                };
                self.valued(cooked, 0, value, hint, wrong && !context.draft);
            }
            Seen::Arg(arg) => self.valued(cooked, 0, &arg.value, base, false),
            Seen::NotACommand | Seen::Extra => self.classify(cooked, 0, base),
            Seen::Flags(pieces) => {
                let mut name = "";
                for piece in pieces {
                    let place = (piece.from, piece.to);
                    match piece.what {
                        What::Flag(flag) => {
                            name = flag.names.first().copied().unwrap_or_default();
                            self.paint_piece(cooked, place, "option");
                        }
                        What::Maybe => self.paint_piece(cooked, place, "option"),
                        What::Unknown => {
                            let kind = if wrong { "option.unknown" } else { "option" };
                            self.paint_piece(cooked, place, kind);
                        }
                        What::Sign => self.paint_piece(cooked, place, "assign.sign"),
                        What::Value(flag, value) => {
                            let hint = Hint {
                                option: flag.names.first().copied(),
                                ..base
                            };
                            self.valued(cooked, piece.from, value, hint, wrong && !context.draft);
                        }
                        What::Loose => {
                            let hint = Hint {
                                option: Some(name),
                                ..base
                            };
                            self.classify(cooked, piece.from, hint);
                        }
                    }
                }
            }
        }
        true
    }

    /// A value whose option or place is in the spec.
    fn valued(&mut self, cooked: &Cooked, from: usize, value: &Value, hint: Hint<'_>, wrong: bool) {
        let kind = value.kind;
        let text = &cooked.text[from..];
        let whole = cooked.source(from, cooked.text.len());
        let mut hint = Hint {
            value: kind.paint(),
            kind: kind.name(),
            ..hint
        };
        let draft = matches!(self.oracle.reader(hint.tool), Some(r) if is_draft(&r));
        // What can be a file or something else is not missing.
        let place = matches!(
            hint.value,
            ValueKind::File | ValueKind::Dir | ValueKind::Wordlist | ValueKind::NewFile
        );
        // Folders to write in are often made on the way.
        hint.loose = draft || !value.or.is_empty() || kind.name() == "outdir";
        // `whoami` in `nxc -x whoami`: it runs on the other side. A line for
        // Windows is not for a shell to read.
        if kind.name() == "command" {
            if text.contains('\\') || text.contains(HOLE) {
                self.classify(cooked, from, hint);
            } else {
                self.line_in_cooked(cooked, from, Reads::Another, true);
            }
            return;
        }
        if value.at_file && text.len() > 1 && text.starts_with('@') {
            self.regions
                .paint(cooked.source(from, from + 1), "url.sign");
            let file = Hint {
                value: ValueKind::File,
                ..hint
            };
            self.classify(cooked, from + 1, file);
            return;
        }
        if wrong && !fits(value, text) {
            self.regions.paint(whole, "value.unknown");
            return;
        }
        // Several files in one word.
        if place && !value.list.is_empty() && text.contains(value.list) {
            let mut at = from;
            for piece in text.split(value.list) {
                self.classify_piece(cooked, at, at + piece.len(), hint);
                at += piece.len() + value.list.len();
            }
            return;
        }
        self.classify(cooked, from, hint);
    }

    /// Paints a word of a tool without a spec.
    fn with_habits(&mut self, argument: &Argument<'_>, plain: &mut Plain, context: &Context<'_>) {
        let cooked = &argument.cooked;
        let text = cooked.text.as_str();
        let base = context.hint();
        let owed = plain.owed.take();
        // What an option takes by its name is only a guess.
        let guess = plain.guessed && text.len() > 1 && text.starts_with('-');
        if let Some((option, mut value)) = owed.filter(|_| !guess) {
            // `-u http://...`, `-p 8080`: not a user and a password.
            let number = text.bytes().all(|b| b.is_ascii_digit() || b == b',');
            if plain.guessed && (text.contains("://") || (option == "-p" && number)) {
                value = ValueKind::Any;
            }
            // `nxc -p one two three`: they go on until the next option.
            if is_nxc(context.tool)
                && matches!(
                    value,
                    ValueKind::User | ValueKind::Password | ValueKind::Hash
                )
            {
                plain.owed = Some((option.clone(), value));
                plain.guessed = true;
            }
            let hint = Hint {
                value,
                option: Some(&option),
                ..base
            };
            self.classify(cooked, 0, hint);
            return;
        }
        if text == "--" && !plain.only_words {
            plain.only_words = true;
            self.paint_piece(cooked, (0, text.len()), "option");
            return;
        }
        if plain.only_words || text.len() < 2 || !text.starts_with('-') {
            // `less +F`, `date +%s`: neither files nor anything else.
            let tool = context.tool;
            let value = if text.starts_with('+') {
                ValueKind::Text
            } else if plain.no_script {
                // `python3 -m http.server 80`: there is no script to read.
                ValueKind::Any
            } else {
                self.argument_of(tool, plain.words.len())
            };
            if plain.words.is_empty() && is_nxc(tool) && PROTOCOLS.contains(&text) {
                self.regions.paint(argument.word.span, "subcommand");
            } else {
                let loose = value == ValueKind::Dir && self.world.has_cdpath();
                self.classify(
                    cooked,
                    0,
                    Hint {
                        value,
                        loose,
                        ..base
                    },
                );
            }
            plain.words.push(cooked.text.clone());
            return;
        }
        // `--url=http://...`
        if let Some(sign) = text.find('=').filter(|_| text.starts_with("--")) {
            let name = &text[..sign];
            self.paint_piece(cooked, (0, sign), "option");
            self.regions
                .paint(cooked.source(sign, sign + 1), "assign.sign");
            let value = self
                .option_of(context.tool, plain, name)
                .or_else(|| plain.habit?.stuck(name))
                .unwrap_or(ValueKind::Any);
            let hint = Hint {
                value,
                option: Some(name),
                ..base
            };
            self.classify(cooked, sign + 1, hint);
            return;
        }
        plain.no_script |= habits::is_interpreter(context.tool)
            && matches!(text, "-c" | "-m" | "-e" | "-E" | "-s" | "-");
        if let Some(value) = self.option_of(context.tool, plain, text) {
            self.paint_piece(cooked, (0, text.len()), "option");
            plain.owed = Some((text.to_owned(), value));
            plain.guessed = plain.habit.is_none();
            return;
        }
        // `-lvnp 4444`: several, and the last one takes the next word.
        if let Some(value) = plain.cluster(text) {
            self.paint_piece(cooked, (0, text.len()), "option");
            plain.owed = Some((text.to_owned(), value));
            return;
        }
        // `-p80,443`: not an option by that name, but `-p` takes a value.
        if !text.starts_with("--")
            && let Some((cut, _)) = text.char_indices().nth(2)
            && let Some(value) = self
                .option_of(context.tool, plain, &text[..cut])
                .or_else(|| plain.habit?.stuck(&text[..cut]))
            && value != ValueKind::Text
        {
            self.regions.paint(cooked.source(0, cut), "option");
            let hint = Hint {
                value,
                option: Some(&text[..cut]),
                ..base
            };
            self.classify(cooked, cut, hint);
            return;
        }
        self.paint_piece(cooked, (0, text.len()), "option");
    }

    /// What an option takes, when it is known to take something.
    fn option_of(&self, tool: &str, plain: &Plain, option: &str) -> Option<ValueKind> {
        if let Some(habit) = plain.habit {
            return habit.option(option);
        }
        let words: Vec<&str> = plain.words.iter().map(String::as_str).collect();
        match self.oracle.option(tool, &words, option) {
            Known::Yes(info) => info.value,
            _ if plain.logs_in && option == "-u" => Some(ValueKind::User),
            _ if plain.logs_in && option == "-p" => Some(ValueKind::Password),
            _ => habits::by_name(option),
        }
    }

    fn argument_of(&self, tool: &str, index: usize) -> ValueKind {
        habits::find(tool).map_or_else(
            || self.oracle.argument(tool, index),
            |habit| habit.argument(index),
        )
    }

    /// `alias ll='ls -la'`: a line of its own.
    fn alias_value(&mut self, word: &Word, items: &[usize], script: &Script) {
        // Those of `-g` and `-s` are pieces of one.
        let special = items.iter().any(|i| {
            script.items.get(*i).is_some_and(|item| {
                let text = item.span.of(self.line);
                item.role == Role::Arg && text.starts_with('-') && text.contains(['g', 's'])
            })
        });
        let Some(sign) = nosh_line::expand::assignment(word.span.of(self.line)) else {
            return;
        };
        if !special {
            let cooked = word.cook(self.line);
            let from = cooked.offset(word.span.start + sign);
            self.line_in_cooked(&cooked, from, Reads::Ours, false);
        }
    }
}

/// The walk over the arguments of a tool without a spec.
struct Plain {
    habit: Option<&'static habits::Habit>,
    owed: Option<(String, ValueKind)>,
    /// What is owed is a guess by the option's name, or may have ended.
    guessed: bool,
    /// A tool nobody knows that has both `-u` and `-p`.
    logs_in: bool,
    only_words: bool,
    /// The code of an interpreter is in its options, not in a file.
    no_script: bool,
    words: Vec<String>,
}

impl Plain {
    fn new(tool: &str, before: &[String]) -> Self {
        Self {
            habit: habits::find(tool),
            owed: None,
            guessed: false,
            logs_in: false,
            only_words: false,
            no_script: false,
            words: before
                .iter()
                .filter(|w| !w.starts_with('-'))
                .cloned()
                .collect(),
        }
    }
}

impl Plain {
    /// What `-lvnp` takes: what its last letter does, if none of the others
    /// takes anything.
    fn cluster(&self, text: &str) -> Option<ValueKind> {
        let habit = self.habit?;
        let letters = text.strip_prefix('-')?;
        if !(2..8).contains(&letters.len()) || !letters.bytes().all(|b| b.is_ascii_alphabetic()) {
            return None;
        }
        let of = |letter: char| habit.option(&format!("-{letter}"));
        let last = letters.chars().next_back()?;
        let before = &letters[..letters.len() - 1];
        before.chars().all(|c| of(c).is_none()).then(|| of(last))?
    }
}

/// Whether a value is one of the few its option takes, when they are few and
/// all of them are known.
fn fits(value: &Value, text: &str) -> bool {
    if text.contains(HOLE) || text.is_empty() {
        return true;
    }
    if let Ok(number) = text.parse::<f64>()
        && matches!(value.kind.name(), "int" | "float")
    {
        return value.min.is_none_or(|m| number >= m) && value.max.is_none_or(|m| number <= m);
    }
    let closed = value.kind.name() == "enum"
        && value.choices.len() > 1
        && value.table.is_empty()
        && value.or.is_empty()
        && value.suffix.is_empty()
        && !value.optional;
    if !closed {
        return true;
    }
    // `--mode reverse:http://...`: the choice, and something of its own.
    let one = |piece: &str| {
        let name = piece.split([':', '=', '@']).next().unwrap_or(piece);
        value.choices.iter().any(|c| {
            let choice = c.value.trim_end_matches([':', '=', '@']);
            choice.eq_ignore_ascii_case(piece) || choice.eq_ignore_ascii_case(name)
        })
    };
    if value.list.is_empty() {
        one(text)
    } else {
        text.split(value.list)
            .all(|piece| piece.is_empty() || one(piece))
    }
}

/// `-m 1000` of hashcat, `--format=NT` of john.
fn digest_of(tool: &str, words: &[Argument<'_>]) -> Option<Kind> {
    let names: &[&str] = match tool {
        "hashcat" => &["-m", "--hash-type"],
        "john" => &["--format", "-format"],
        _ => return None,
    };
    let mut words = words.iter().map(|w| w.cooked.text.as_str());
    while let Some(word) = words.next() {
        for name in names {
            let Some(rest) = word.strip_prefix(name) else {
                continue;
            };
            let value = match rest.strip_prefix('=') {
                Some(value) => value,
                None if rest.is_empty() => words.next()?,
                None => rest,
            };
            return hash::format(value);
        }
    }
    None
}

/// The words a fuzzer puts its own in: `-w users.txt:USER`.
fn keywords_of(tool: &str, words: &[Argument<'_>], mut known: Vec<String>) -> Vec<String> {
    if tool == "find" || tool == "parallel" {
        known.push("{}".to_owned());
    }
    if !matches!(tool, "ffuf" | "wfuzz" | "x8") {
        return known;
    }
    let mut after = false;
    for word in words {
        let text = word.cooked.text.as_str();
        if after
            && let Some((_, name)) = text.rsplit_once(':')
            && name.len() > 1
            && name
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        {
            known.push(name.to_owned());
        }
        after = matches!(text, "-w" | "--wordlist");
    }
    known
}

fn has_glob(word: &Word) -> bool {
    word.parts
        .iter()
        .any(|p| p.kind == nosh_line::PartKind::Glob)
}

/// The words of an alias from its command on, without the `sudo` before it.
fn after_prefixes(value: &str) -> impl Iterator<Item = &str> {
    let mut words = value.split_ascii_whitespace().peekable();
    while let Some(spec) = words.peek().and_then(|w| nosh_line::prefix::find(w)) {
        words.next();
        while let Some(option) = words.next_if(|w| w.starts_with('-') || w.contains('=')) {
            if spec.valued.contains(&option) {
                words.next();
            }
        }
        for _ in 0..spec.words {
            words.next();
        }
    }
    words
}
