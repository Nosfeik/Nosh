//! The variables of a line: whose they are, and whether they exist.

use crate::classify::credentials;
use crate::paint::Painter;
use crate::regions::Kind;
use crate::world::VarState;
use nosh_line::{Command, Item, ItemKind, Script, Span};

/// The variables of a session: those that are theirs, and those that are mine.
const THEIRS: &[&str] = &[
    "DC", "DC_HOST", "DC_IP", "DOMAIN", "IP", "RHOST", "RHOSTS", "RPORT", "SUBNET", "TARGET",
    "TARGETS", "URL", "VHOST",
];
const MINE: &[&str] = &["ATTACKER_IP", "IFACE", "INTERFACE", "LHOST", "LPORT"];
const SECRET: &[&str] = &["HASH", "NTHASH", "NT_HASH"];

fn kind(name: &str) -> Kind {
    if THEIRS.contains(&name) {
        "var.target"
    } else if MINE.contains(&name) {
        "var.mine"
    } else if SECRET.contains(&name) || credentials::secret_name(name) {
        "var.secret"
    } else {
        "var"
    }
}

fn is_name(text: &str) -> bool {
    text.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

impl Painter<'_> {
    /// The kind of `$name`, asking the shell about it if need be.
    pub(crate) fn variable(&mut self, name: Span, span: Span) -> Kind {
        let text = name.of(self.line);
        // `$1`, `$?`: they are the shell's own.
        if !is_name(text) {
            return "var";
        }
        let kind = kind(text);
        // `${x:-y}`, `${x:=y}`, `${+x}`, `${(P)x}`: written for when it is
        // not there, or it is not that one.
        let before = Span::new(span.start, name.start).of(self.line);
        let rest = Span::new(name.end, span.end).of(self.line);
        let excused = before.contains(['+', '('])
            || rest.starts_with(['-', '=', '+', '?'])
            || [":-", ":=", ":+", ":?", "::="]
                .iter()
                .any(|s| rest.contains(s));
        if excused && rest.contains('=') {
            self.known.push(text.to_owned());
        }
        if excused || self.testing || self.is_known(text) || !self.is_ours() {
            return kind;
        }
        match self.world.var(text) {
            // `$TARG` on the way to `$TARGET`: not worth asking for.
            VarState::Unknown if self.writing(span) && kind == "var" => "var",
            VarState::Unknown => {
                self.ask(text);
                kind
            }
            VarState::Unset if self.writing(span) => kind,
            VarState::Unset => "var.unset",
            VarState::Set(_) => kind,
        }
    }

    fn is_known(&self, name: &str) -> bool {
        self.place.sourced || self.known.iter().any(|n| n == name)
    }

    /// Has the shell tell about a variable.
    pub(crate) fn ask(&mut self, name: &str) {
        if !self.unknown_vars.iter().any(|n| n == name) && self.unknown_vars.len() < 64 {
            self.unknown_vars.push(name.to_owned());
        }
    }

    /// What the variables of the session hold, asked for the first time that a
    /// line has something to compare with them.
    pub(crate) fn session(&mut self, name: &str) -> Option<String> {
        match self.world.var(name) {
            VarState::Set(value) => value.filter(|v| !v.is_empty()),
            VarState::Unset => None,
            VarState::Unknown => {
                self.ask(name);
                None
            }
        }
    }

    /// Notes the variables that a command gives a value to by naming them:
    /// `read -r host`, `local x`, `printf -v out`.
    pub(crate) fn learn_from(&mut self, command: &Command, script: &Script, tool: &str) {
        let sets = matches!(
            tool,
            "read"
                | "vared"
                | "getopts"
                | "mapfile"
                | "readarray"
                | "printf"
                | "print"
                | "local"
                | "typeset"
                | "declare"
                | "integer"
                | "float"
                | "readonly"
                | "export"
                | "let"
                | "sysread"
                | "zparseopts"
                | "strftime"
        );
        if !sets {
            return;
        }
        for index in &command.args {
            let Some(item) = script.items.get(*index) else {
                continue;
            };
            let text = item.span.of(self.line);
            let name = text.split(['=', '?', '+', '-']).next().unwrap_or(text);
            if is_name(name) {
                self.known.push(name.to_owned());
            }
        }
    }

    /// `(( n = 3 ))`: any name in there may be set by it.
    pub(crate) fn learn_from_arith(&mut self, item: &Item) {
        if !matches!(item.kind, ItemKind::Arith { .. }) {
            return;
        }
        let text = item.span.of(self.line);
        let names = text
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .filter(|n| is_name(n))
            .take(64);
        self.known.extend(names.map(str::to_owned));
    }
}
