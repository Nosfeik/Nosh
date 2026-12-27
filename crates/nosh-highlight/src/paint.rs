//! Walks a line that has been read, and paints it.
//!
//! This file has the shell's own things: words, quotes, expansions, signs.
//! The commands and their arguments are in `command.rs`, the lines inside a
//! line in `inside.rs`, the variables in `vars.rs`.

use crate::Region;
use crate::classify::{self, Subject, pair};
use crate::place::{Place, brings_things};
use crate::regions::{Kind, Regions};
use crate::world::{PathKind, VarState, World};
use nosh_line::{
    Cooked, HOLE, Item, ItemKind, Op, Part, PartKind, RedirectKind, Role, Script, Span, Word,
};
use nosh_spec::{Oracle, ValueKind};

/// What came out of painting a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Painted {
    pub regions: Vec<Region>,
    /// Variables in the line the shell has to be asked about.
    pub unknown_vars: Vec<String>,
}

/// Paints `line`, read as `script`, with the cursor at a byte of it.
pub fn paint(
    line: &str,
    cursor: usize,
    script: &Script,
    world: &dyn World,
    oracle: &dyn Oracle,
) -> Painted {
    let mut painter = Painter::new(line, cursor, world, oracle);
    painter.script(script);
    Painted {
        regions: painter.regions.list(),
        unknown_vars: painter.unknown_vars,
    }
}

/// Which shell reads the line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reads {
    /// This one, with its aliases and its variables.
    Ours,
    /// A `sh -c`: it has neither.
    Another,
}

pub(crate) struct Painter<'a> {
    pub line: &'a str,
    pub cursor: usize,
    pub world: &'a dyn World,
    pub oracle: &'a dyn Oracle,
    pub regions: Regions,
    pub unknown_vars: Vec<String>,
    /// The variables the line itself has given a value to so far.
    pub known: Vec<String>,
    pub place: Place,
    pub reads: Reads,
    /// How many lines this one is inside of.
    pub depth: u8,
    /// Where a word starts that is still open: its quote may yet close.
    open: usize,
    /// Inside `[[ ]]` or `[ ]`, where a variable that is not there is fine.
    pub testing: bool,
}

/// What is known of a value besides its text.
#[derive(Clone, Copy)]
pub(crate) struct Hint<'h> {
    pub value: ValueKind,
    /// Its name in the specs.
    pub kind: &'h str,
    pub tool: &'h str,
    pub option: Option<&'h str>,
    /// It may well be something else: what is not there is not missing.
    pub loose: bool,
    pub digest: Option<Kind>,
    pub keywords: &'h [String],
}

impl Hint<'_> {
    pub fn new(value: ValueKind) -> Self {
        Self {
            value,
            kind: "",
            tool: "",
            option: None,
            loose: false,
            digest: None,
            keywords: &[],
        }
    }
}

impl<'a> Painter<'a> {
    pub fn new(line: &'a str, cursor: usize, world: &'a dyn World, oracle: &'a dyn Oracle) -> Self {
        Self {
            line,
            cursor,
            world,
            oracle,
            regions: Regions::new(line.len()),
            unknown_vars: Vec::new(),
            known: Vec::new(),
            place: Place::default(),
            reads: Reads::Ours,
            depth: 0,
            open: usize::MAX,
            testing: false,
        }
    }

    /// Whether what this shell knows (aliases, variables) counts here.
    pub fn is_ours(&self) -> bool {
        self.reads == Reads::Ours && !self.place.is_elsewhere()
    }

    /// Paints everything in order, so that each command is read knowing what
    /// those before it did.
    pub fn script(&mut self, script: &Script) {
        let mut commands = script.commands.iter().peekable();
        let mut shells: Vec<Place> = Vec::new();
        let open = script.items.last().and_then(|item| {
            let word = item.word()?;
            (!word.closed()).then_some(item.span.start)
        });
        let outer = self.open;
        self.open = open.unwrap_or(outer);
        for (index, item) in script.items.iter().enumerate() {
            while let Some(command) = commands.next_if(|c| c.span.end <= item.span.start) {
                self.command(command, script);
            }
            match &item.kind {
                ItemKind::Op(Op::Open) => shells.push(self.place.clone()),
                ItemKind::Op(Op::Close) => {
                    if let Some(place) = shells.pop() {
                        self.place.return_to(&place);
                    }
                }
                _ => {}
            }
            self.item(index, item, script);
        }
        for command in commands {
            self.command(command, script);
        }
        self.open = outer;
    }

    fn item(&mut self, index: usize, item: &Item, script: &Script) {
        let role = item.role;
        let text = item.span.of(self.line);
        if role == Role::Stray {
            // `fi` may be on its way to be `find`.
            let kind = match item.kind {
                _ if !self.writing(item.span) => "stray",
                ItemKind::Word(_) => "command.partial",
                _ => "separator",
            };
            self.regions.paint(item.span, kind);
            return;
        }
        self.testing = role == Role::Condition || (self.testing && role == Role::Arg);
        match &item.kind {
            ItemKind::Comment => self.regions.paint(item.span, "comment"),
            ItemKind::HereDoc { body, inner, .. } => {
                self.regions.paint(*body, "heredoc");
                let end = Span::new(body.end, item.span.end);
                self.regions.paint(end, "heredoc.tag");
                self.parts(inner);
                self.here_document(*body, inner, script, item);
            }
            ItemKind::Op(_) => self.regions.paint(item.span, "separator"),
            ItemKind::Redirect(_) => self.regions.paint(item.span, "redirect"),
            ItemKind::Arith { inner, .. } => {
                self.learn_from_arith(item);
                self.regions.paint(item.span, "arith");
                self.parts(inner);
            }
            ItemKind::Word(word) => {
                let base = match role {
                    Role::Reserved => Some("reserved"),
                    Role::Prefix => Some("prefix"),
                    Role::PrefixArg if text.starts_with('-') => Some("option"),
                    Role::PrefixArg => Some("prefix.value"),
                    Role::FunctionName => Some("function"),
                    Role::LoopVar => Some("assign"),
                    Role::Count => Some("number"),
                    Role::Condition if is_test(text) => Some("reserved"),
                    _ => None,
                };
                if let Some(kind) = base {
                    self.regions.paint(item.span, kind);
                }
                if role == Role::Command {
                    self.testing = matches!(text, "[" | "test");
                }
                self.parts(&word.parts);
                match role {
                    Role::Assign => self.assignment(word),
                    Role::RedirectTarget => {
                        self.redirect_target(word, index.checked_sub(1).map(|i| &script.items[i]));
                    }
                    Role::HereString | Role::LoopWord | Role::Element => {
                        self.value(word, Hint::new(ValueKind::Any));
                    }
                    Role::Condition if base.is_none() => {
                        self.value(word, Hint::new(ValueKind::Any));
                        // `[[ -f x ]] && source x`: it is known that it may not be.
                        self.place.wrote();
                    }
                    Role::HereTag => self.regions.paint(item.span, "heredoc.tag"),
                    Role::LoopVar => self.known.push(text.to_owned()),
                    Role::FunctionName => self.place.functions.push(text.to_owned()),
                    _ => {}
                }
            }
        }
    }

    /// Quotes, escapes, expansions and globs.
    pub fn parts(&mut self, parts: &[Part]) {
        for part in parts {
            match &part.kind {
                PartKind::Literal => {}
                PartKind::Escape => self.regions.paint(part.span, "escape"),
                PartKind::Single { closed } => self.quotes(part.span, 1, *closed),
                PartKind::Dollar { closed } => self.quotes(part.span, 2, *closed),
                PartKind::Double { parts, closed } => {
                    self.quotes(part.span, 1, *closed);
                    self.parts(parts);
                }
                PartKind::Param {
                    name,
                    inner,
                    closed,
                    ..
                } => {
                    let kind = if *closed {
                        self.variable(*name, part.span)
                    } else {
                        "var"
                    };
                    self.regions.paint(part.span, kind);
                    self.parts(inner);
                }
                PartKind::Subst { script, .. } => {
                    // The signs are painted; what is inside starts clean, and
                    // leaves nothing behind but its files.
                    self.regions.paint(part.span, "subst");
                    self.regions.clear(script.span);
                    let (place, known) = (self.place.clone(), self.known.len());
                    let testing = std::mem::replace(&mut self.testing, false);
                    self.script(script);
                    self.testing = testing;
                    self.known.truncate(known);
                    self.place = place;
                }
                PartKind::Arith { inner, .. } => {
                    self.regions.paint(part.span, "arith");
                    self.parts(inner);
                }
                PartKind::Glob => self.regions.paint(part.span, "glob"),
                PartKind::Tilde => self.regions.paint(part.span, "tilde"),
                PartKind::Brace => self.regions.paint(part.span, "brace"),
                PartKind::History => self.regions.paint(part.span, "history"),
            }
        }
    }

    /// A string: its text, and its quotes apart. One that is not closed has
    /// the blame on the quote that opens it.
    fn quotes(&mut self, span: Span, open: usize, closed: bool) {
        self.regions.paint(span, "string");
        let first = Span::new(span.start, span.start + open);
        if closed {
            self.regions.paint(first, "string.quote");
            self.regions
                .paint(Span::new(span.end - 1, span.end), "string.quote");
        } else {
            self.regions.paint(first, "string.unclosed");
        }
    }

    /// Whether the cursor is in this piece, or right after it: what is being
    /// written is not wrong yet.
    pub fn writing(&self, span: Span) -> bool {
        (span.start < self.cursor && self.cursor <= span.end) || span.start >= self.open
    }

    /// `NAME=value`, before a command or after `export`.
    fn assignment(&mut self, word: &Word) {
        let Some(sign) = nosh_line::expand::assignment(word.span.of(self.line)) else {
            return;
        };
        let start = word.span.start;
        let plus = usize::from(self.line.as_bytes().get(start + sign - 2) == Some(&b'+'));
        let name = Span::new(start, start + sign - 1 - plus);
        self.regions.paint(name, "assign");
        self.regions
            .paint(Span::new(name.end, start + sign), "assign.sign");
        let text = name.of(self.line);
        let (value, kind) = pair::hint(text);
        let hint = Hint {
            kind,
            ..Hint::new(value)
        };
        let cooked = word.cook(self.line);
        self.classify(&cooked, cooked.offset(start + sign), hint);
        self.fade_quotes(&word.parts);
        if matches!(text, "PATH" | "path" | "fpath") {
            self.place.installed = true;
        }
        let bare = text.split('[').next().unwrap_or(text);
        self.known.push(bare.to_owned());
    }

    fn redirect_target(&mut self, word: &Word, sign: Option<&Item>) {
        let text = word.span.of(self.line);
        let hint = match sign.map(|i| &i.kind) {
            Some(ItemKind::Redirect(r)) => match r.kind {
                // `>` over a file that is there: it will be gone.
                RedirectKind::Write | RedirectKind::Both if self.erases(sign, word) => {
                    self.regions.paint(word.span, "path.over");
                    return;
                }
                RedirectKind::Duplicate => {
                    if text == "-" || text.bytes().all(|b| b.is_ascii_digit()) {
                        self.regions.paint(word.span, "redirect");
                        return;
                    }
                    ValueKind::NewFile
                }
                RedirectKind::Read => ValueKind::File,
                _ => ValueKind::NewFile,
            },
            _ => ValueKind::File,
        };
        self.value(word, Hint::new(hint));
        if hint == ValueKind::NewFile && text != "/dev/null" {
            self.place.wrote();
        }
    }

    fn erases(&self, sign: Option<&Item>, word: &Word) -> bool {
        let sign = sign.map_or("", |s| s.span.of(self.line));
        let cooked = word.cook(self.line);
        !sign.contains(">>")
            && self.expand(&cooked, 0).is_some_and(|path| {
                !path.starts_with("/dev/") && self.place.path(self.world, &path) == PathKind::File
            })
    }

    pub fn value(&mut self, word: &Word, hint: Hint<'_>) {
        self.classify(&word.cook(self.line), 0, hint);
        self.fade_quotes(&word.parts);
    }

    /// Shows a value, from byte `from` of its text, to the classifiers.
    pub fn classify(&mut self, cooked: &Cooked, from: usize, hint: Hint<'_>) {
        self.classify_piece(cooked, from, cooked.text.len(), hint);
    }

    /// The same with a piece of it, `from..to`.
    pub fn classify_piece(&mut self, cooked: &Cooked, from: usize, to: usize, hint: Hint<'_>) {
        let Some(text) = cooked.text.get(from..to).filter(|t| !t.is_empty()) else {
            return;
        };
        let expanded = if text.contains(HOLE) {
            self.expand_piece(cooked, from, to)
        } else {
            None
        };
        let subject = Subject {
            text,
            expanded: match &expanded {
                Some(known) => Some(known),
                None => (!text.contains(HOLE)).then_some(text),
            },
            hint: hint.value,
            kind: hint.kind,
            tool: hint.tool,
            option: hint.option,
            loose: hint.loose,
            typing: self.writing(cooked.source(from, to)),
            digest: hint.digest,
            keywords: hint.keywords,
            place: &self.place,
            world: self.world,
        };
        let mut marks = classify::classify(&subject);
        let mut mine = false;
        for mark in &mut marks {
            mark.kind = match mark.kind {
                "ip" | "domain" => self.whose(&text[mark.start..mark.end], mark.kind, hint.tool),
                // The port goes with its host.
                "port" | "port.sign" if mine => "port.mine",
                kind => kind,
            };
            mine =
                matches!(mark.kind, "ip.mine" | "port.mine") || (mine && mark.kind == "url.sign");
        }
        for mark in marks {
            // A variable keeps its own color inside an address or a URL.
            for (at, piece) in without_holes(text, mark.start, mark.end) {
                let span = cooked.source(from + at, from + at + piece);
                self.regions.paint(span, mark.kind);
            }
        }
    }

    /// Paints a piece of a word, but for the variables in it.
    pub fn paint_piece(&mut self, cooked: &Cooked, (from, to): (usize, usize), kind: Kind) {
        for (at, length) in without_holes(&cooked.text, from, to) {
            self.regions.paint(cooked.source(at, at + length), kind);
        }
    }

    /// Whose a host is: the target of now, me, or somebody out of the
    /// engagement.
    fn whose(&mut self, host: &str, kind: Kind, tool: &str) -> Kind {
        let host = host.trim_matches(['[', ']']);
        if host.is_empty() || host.contains(HOLE) {
            return kind;
        }
        let same = |value: &str| same_host(value, host);
        if self.session("TARGET").is_some_and(|t| same(&t)) {
            return "target";
        }
        if kind == "ip" && self.session("LHOST").is_some_and(|h| same(&h)) {
            return "ip.mine";
        }
        // This machine, or the one on the other side of a tunnel.
        if host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|a| a.is_loopback() || a.is_unspecified())
            || host == "localhost"
        {
            return kind;
        }
        match self.world.in_scope(host) {
            // Where tools and packages come from is nobody's target.
            Some(false) if !brings_things(tool) => "outside",
            _ => kind,
        }
    }

    /// The quotes around a password fade with it.
    pub fn fade_quotes(&mut self, parts: &[Part]) {
        for part in parts {
            let open = match part.kind {
                PartKind::Single { closed: true } | PartKind::Double { closed: true, .. } => 1,
                PartKind::Dollar { closed: true } => 2,
                _ => continue,
            };
            let (first, last) = (part.span.start + open, part.span.end - 1);
            if first < last
                && self.regions.at(first) == Some("secret")
                && self.regions.at(last - 1) == Some("secret")
            {
                let start = Span::new(part.span.start, first);
                self.regions.paint(start, "secret");
                self.regions.paint(Span::new(last, part.span.end), "secret");
            }
        }
    }

    /// The text with the variables whose value is known in place; `None` when
    /// something in it cannot be known.
    pub fn expand(&self, cooked: &Cooked, from: usize) -> Option<String> {
        self.expand_piece(cooked, from, cooked.text.len())
    }

    fn expand_piece(&self, cooked: &Cooked, from: usize, to: usize) -> Option<String> {
        let text = cooked.text.get(from..to)?;
        let mut out = String::new();
        let mut last = 0;
        for (at, _) in text.match_indices(HOLE) {
            out.push_str(&text[last..at]);
            last = at + HOLE.len_utf8();
            let source = cooked.source(from + at, from + last).of(self.line);
            let name = source.strip_prefix('$')?;
            let name = name
                .strip_prefix('{')
                .and_then(|n| n.strip_suffix('}'))
                .unwrap_or(name);
            // One that the line changes is not what the shell says any more.
            let ours = self.is_ours() && !self.known.iter().any(|k| k == name);
            match self.world.var(name) {
                VarState::Set(Some(value)) if ours => out.push_str(&value),
                _ => return None,
            }
        }
        out.push_str(&text[last..]);
        Some(out)
    }
}

/// Whether the value of `$TARGET` (an address, a name, a URL) is this host.
fn same_host(value: &str, host: &str) -> bool {
    let bare = value.split_once("://").map_or(value, |(_, rest)| rest);
    let bare = bare.split(['/', '?']).next().unwrap_or(bare);
    let bare = bare.rsplit('@').next().unwrap_or(bare);
    let end = classify::target::host_end(bare);
    bare[..end]
        .trim_matches(['[', ']'])
        .eq_ignore_ascii_case(host)
}

/// The pieces of `start..end` that are text and not holes.
pub(crate) fn without_holes(text: &str, start: usize, end: usize) -> Vec<(usize, usize)> {
    let mut pieces = Vec::new();
    let mut at = start;
    for piece in text.get(start..end).unwrap_or_default().split(HOLE) {
        if !piece.is_empty() {
            pieces.push((at, piece.len()));
        }
        at += piece.len() + HOLE.len_utf8();
    }
    pieces
}

/// The signs and tests of `[[ ]]`.
fn is_test(text: &str) -> bool {
    matches!(text, "=" | "==" | "!=" | "=~" | "<" | ">" | "!")
        || (text.len() == 2 && text.starts_with('-') && text.as_bytes()[1].is_ascii_alphabetic())
        || matches!(
            text,
            "-eq" | "-ne" | "-lt" | "-gt" | "-le" | "-ge" | "-nt" | "-ot" | "-ef"
        )
}
