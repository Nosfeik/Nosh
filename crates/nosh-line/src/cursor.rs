//! What the cursor is on, for whoever completes the line.

use crate::{Command, Item, ItemKind, Part, PartKind, RedirectKind, Role, Script, Span, Word};

/// The quote the cursor is inside of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quote {
    None,
    Single,
    Double,
    Dollar,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct At<'a> {
    /// The innermost script: inside `$(...)`, that one.
    pub script: &'a Script,
    /// The command being written; `None` in a `for`, a `[[` or an empty line.
    pub command: Option<&'a Command>,
    /// The word under the cursor; `None` when a new one would start.
    pub word: Option<&'a Item>,
    /// The role that word has, or that a word typed here would have.
    pub role: Role,
    /// How many arguments of the command are before the cursor's word.
    pub index: usize,
    /// The word's text before the cursor, without quotes.
    pub before: String,
    /// What a completion replaces: from the word's start to the cursor.
    pub span: Span,
    pub quote: Quote,
}

/// Looks at byte `cursor` of `src`, which `script` was read from.
pub fn at<'a>(script: &'a Script, src: &str, cursor: usize) -> At<'a> {
    let inside = script
        .items
        .iter()
        .filter(|i| i.span.start < cursor && cursor <= i.span.end)
        .find_map(|i| match &i.kind {
            ItemKind::Word(word) => inner(&word.parts, cursor),
            ItemKind::Arith { inner: parts, .. } => inner(parts, cursor),
            _ => None,
        });
    if let Some(inside) = inside {
        return at(inside, src, cursor);
    }
    let word = script
        .items
        .iter()
        .find(|i| i.word().is_some() && i.span.touches(cursor));
    let command = script
        .commands
        .iter()
        .rev()
        .find(|c| c.span.start <= cursor && reaches(script, c, cursor));
    let start = word.map_or(cursor, |w| w.span.start);
    At {
        script,
        command,
        word,
        role: word.map_or_else(|| next_role(script, command, cursor), |w| w.role),
        index: command.map_or(0, |c| {
            c.args
                .iter()
                .filter(|a| script.items[**a].span.end < start.max(1))
                .count()
        }),
        before: word
            .and_then(Item::word)
            .map(|w| w.cook_until(src, cursor).text)
            .unwrap_or_default(),
        span: Span::new(start, cursor),
        quote: word
            .and_then(Item::word)
            .map_or(Quote::None, |w| quote(w, cursor)),
    }
}

/// Whether nothing but blanks separates the command from the cursor.
fn reaches(script: &Script, command: &Command, cursor: usize) -> bool {
    cursor <= command.span.end
        || !script
            .items
            .iter()
            .any(|i| i.span.start >= command.span.end && i.span.start < cursor)
}

fn next_role(script: &Script, command: Option<&Command>, cursor: usize) -> Role {
    let last = script.items.iter().rev().find(|i| i.span.end <= cursor);
    if let Some(ItemKind::Redirect(redirect)) = last.map(|i| &i.kind) {
        return match redirect.kind {
            RedirectKind::HereDoc => Role::HereTag,
            RedirectKind::HereString => Role::HereString,
            _ => Role::RedirectTarget,
        };
    }
    if command.is_some_and(|c| c.name.is_some()) {
        return Role::Arg;
    }
    match last.map(|i| i.role) {
        Some(role @ (Role::LoopWord | Role::Condition | Role::Element)) => role,
        _ => Role::Command,
    }
}

fn inner(parts: &[Part], cursor: usize) -> Option<&Script> {
    parts
        .iter()
        .filter(|p| {
            p.span.start < cursor && (cursor < p.span.end || (cursor == p.span.end && !p.closed()))
        })
        .find_map(|part| match &part.kind {
            PartKind::Subst { script, .. } => (cursor >= script.span.start).then_some(&**script),
            PartKind::Double { parts, .. } => inner(parts, cursor),
            PartKind::Param { inner: parts, .. } | PartKind::Arith { inner: parts, .. } => {
                inner(parts, cursor)
            }
            _ => None,
        })
}

fn quote(word: &Word, cursor: usize) -> Quote {
    word.parts
        .iter()
        .find(|p| {
            p.span.start < cursor && (cursor < p.span.end || (cursor == p.span.end && !p.closed()))
        })
        .map_or(Quote::None, |p| match p.kind {
            PartKind::Single { .. } => Quote::Single,
            PartKind::Double { .. } => Quote::Double,
            PartKind::Dollar { .. } => Quote::Dollar,
            _ => Quote::None,
        })
}
