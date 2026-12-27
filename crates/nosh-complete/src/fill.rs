//! A template, written with what is known already.

use crate::request::Request;
use crate::values::{found, variables};
use crate::world::World;
use nosh_spec::{Hole, Template, TemplatePiece, wordlists};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Filled {
    pub line: String,
    pub holes: Vec<Spot>,
}

/// A hole of the line, in bytes of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spot {
    pub start: usize,
    pub end: usize,
    /// It has something in it, not only its name.
    pub full: bool,
    /// Those with the same number are the same value.
    pub same: usize,
    /// What it is called, without braces.
    pub label: &'static str,
}

pub fn fill(template: &Template, request: &Request, world: &dyn World) -> Filled {
    let mut filled = Filled::default();
    let mut sources: Vec<&str> = Vec::new();
    // Whether what is written so far leaves a `'` open.
    let mut literal = false;
    for piece in template.pieces() {
        match piece {
            TemplatePiece::Text(text) => {
                literal = inside(literal, &text);
                filled.line.push_str(&text);
            }
            TemplatePiece::Hole(hole) => {
                let same = sources.iter().position(|s| *s == hole.source);
                let same = same.unwrap_or_else(|| {
                    sources.push(hole.source);
                    sources.len() - 1
                });
                let value = known(hole, literal, request, world);
                let start = filled.line.len();
                match &value {
                    Some(value) => filled.line.push_str(value),
                    None => filled.line.push_str(&format!("{{{}}}", hole.label())),
                }
                filled.holes.push(Spot {
                    start,
                    end: filled.line.len(),
                    full: value.is_some(),
                    same,
                    label: hole.label(),
                });
            }
        }
    }
    filled
}

/// Whether a single quote is open after `text`.
fn inside(mut open: bool, text: &str) -> bool {
    let mut double = false;
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' if !open => {
                chars.next();
            }
            '"' if !open => double = !double,
            '\'' if !double => open = !open,
            _ => {}
        }
    }
    open
}

/// What goes in a hole, when it can be known.
fn known(hole: Hole, literal: bool, request: &Request, world: &dyn World) -> Option<String> {
    let default = (!hole.default.is_empty()).then(|| hole.default.to_owned());
    let kind = hole.kind;
    // One with a name of its own is not the session's: `{url#callback}`.
    if !hole.name.is_empty() || (kind.secret() && default.is_some()) {
        return default;
    }
    let variable = |names: &[&'static str]| {
        let (name, value) = request.var(names)?;
        if literal {
            // `$` means nothing in there, and a secret is not told to us.
            value.map(str::to_owned)
        } else {
            Some(format!("${name}"))
        }
    };
    if let Some(value) = variable(variables(kind)) {
        return Some(value);
    }
    if default.is_some() {
        return default;
    }
    let tunnel = || {
        let list = world.interfaces();
        let is_tunnel = |name: &str| {
            ["tun", "tap", "wg", "ppp"]
                .iter()
                .any(|t| name.starts_with(t))
        };
        list.into_iter()
            .find(|(name, address)| address.is_ipv4() && is_tunnel(name))
    };
    match kind.name() {
        "url" => {
            let (_, target) = request.var(&["TARGET", "RHOST"])?;
            if target?.contains(['/', ' ']) {
                return None;
            }
            Some(format!("http://{}", variable(&["TARGET", "RHOST"])?))
        }
        "lhost" => Some(tunnel()?.1.to_string()),
        "interface" => Some(tunnel()?.0),
        "wordlist" | "rules" | "userlist" | "passlist" => {
            let purpose = match kind.name() {
                "userlist" => "users",
                "passlist" => "passwords",
                _ => hole.purpose,
            };
            let purpose = wordlists::purpose(purpose)?;
            let (path, ..) = found(world, purpose).next()?;
            let path = path.to_string_lossy().into_owned();
            // One with a blank would need quotes: better chosen by hand.
            (!path.contains([' ', '\'', '$'])).then_some(path)
        }
        _ => None,
    }
}
