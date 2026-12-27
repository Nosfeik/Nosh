//! What of a line must not be written down: passwords, tokens, keys.
//!
//! [`find`] gives each one with its place and its real value; [`mark`] puts a
//! variable where it was, minding the quotes around it, so that the line can
//! run again while that variable has the value:
//!
//! ```text
//! nxc smb 10.10.10.5 -u ana -p 'Verano2026!'  ->  ... -p $NOSH_SECRET_1
//! curl -H 'Authorization: Bearer eyJ...'      ->  ... 'Authorization: Bearer '$NOSH_SECRET_1
//! ```
//!
//! - `scan`: goes through the line, and asks the specs what each word is.
//! - `shape`: what gives itself away wherever it is: `user:password@host`,
//!   `Authorization:`, `"password": "x"`, a token.
//! - `tools`: what the specs do not have.

mod scan;
mod shape;
mod tools;

use nosh_line::{Aliases, ItemKind, Options, Part, PartKind, Script, Span};

/// What is wanted, and what can be asked.
pub struct Rules<'a> {
    /// Whether a hash is a secret too.
    pub hashes: bool,
    pub options: Options,
    /// Whether there is a file by that name: `-p passwords.txt`.
    pub file: &'a dyn Fn(&str) -> bool,
    pub aliases: &'a dyn Aliases,
    /// Secrets that were seen before: they are, wherever they are.
    pub known: &'a [String],
}

/// A value to take out of the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Secret {
    /// What to replace, in bytes: the quotes of the value go too when they
    /// have nothing else inside.
    pub span: Span,
    /// The value, without quotes.
    pub value: String,
    /// Around the variable: a quote to close and one to open again.
    pub before: String,
    pub after: String,
}

/// The secrets of a line, in order, without overlaps.
pub fn find(line: &str, rules: &Rules<'_>) -> Vec<Secret> {
    let script = nosh_line::parse_with(line, rules.options, rules.aliases);
    let mut found = Vec::new();
    scan::script(line, &script, rules, 0, &mut found);
    // `echo 'Verano2026!' | tee pass; nxc ... -p 'Verano2026!'`: both.
    let values: Vec<String> = found
        .iter()
        .map(|f| &f.value)
        .chain(rules.known)
        .filter(|v| sturdy(v))
        .cloned()
        .collect();
    if !values.is_empty() {
        scan::again(line, &script, &values, &mut found);
    }
    join(line, found)
        .into_iter()
        .map(|found| wrap(line, &script, found))
        .collect()
}

/// Not a word that can be there for another reason: `admin` is a user too.
fn sturdy(value: &str) -> bool {
    let letters = value.chars().any(char::is_alphabetic);
    let others = value.chars().any(|c| !c.is_alphabetic());
    value.chars().count() >= 6 && letters && others
}

/// The line with a variable in the place of each secret. `name` gives the one
/// for a value: `NOSH_SECRET_1`.
pub fn mark(line: &str, secrets: &[Secret], mut name: impl FnMut(&str) -> String) -> String {
    let mut out = String::with_capacity(line.len());
    let mut at = 0;
    for secret in secrets {
        out.push_str(&line[at..secret.span.start]);
        out.push_str(&secret.before);
        out.push_str(&name(&secret.value));
        out.push_str(&secret.after);
        at = secret.span.end;
    }
    out.push_str(&line[at..]);
    out
}

/// A piece of the line that is a secret, without its quotes.
#[derive(Debug, Clone)]
struct Found {
    start: usize,
    end: usize,
    value: String,
}

/// In order, one for each place. Two rules can see the same value, and one of
/// them more of it than the other.
fn join(line: &str, mut found: Vec<Found>) -> Vec<Found> {
    found.retain(|f| f.start < f.end && !f.value.is_empty());
    found.sort_by_key(|f| (f.start, std::cmp::Reverse(f.end)));
    let mut out: Vec<Found> = Vec::new();
    for next in found {
        match out.last_mut() {
            Some(last) if next.start < last.end => {
                if next.end > last.end {
                    last.end = next.end;
                    last.value = line[last.start..last.end].to_owned();
                }
            }
            _ => out.push(next),
        }
    }
    out
}

/// A quoted piece of a word: its sign, where it is, and what is inside.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Quote {
    open: &'static str,
    close: &'static str,
    outer: Span,
    inner: Span,
}

fn wrap(line: &str, script: &Script, found: Found) -> Secret {
    let first = quote(script, found.start, found.start + 1);
    let last = quote(script, found.end - 1, found.end);
    let mut secret = Secret {
        span: Span::new(found.start, found.end),
        value: found.value,
        before: String::new(),
        after: String::new(),
    };
    // Double quotes let a variable through.
    let through = first == last && first.is_none_or(|q| q.open == "\"");
    if !through {
        if let Some(quote) = first {
            if quote.inner.start == secret.span.start {
                secret.span.start = quote.outer.start;
            } else {
                quote.close.clone_into(&mut secret.before);
            }
        }
        if let Some(quote) = last {
            if quote.inner.end == secret.span.end {
                secret.span.end = quote.outer.end;
            } else {
                quote.open.clone_into(&mut secret.after);
            }
        }
    }
    // `$NOSH_SECRET_1x` is another variable, and zsh would take `:h` and `[1]`
    // as part of it too.
    let glued = secret.after.is_empty()
        && line[secret.span.end..]
            .starts_with(|c: char| c.is_alphanumeric() || matches!(c, '_' | ':' | '['));
    if glued {
        secret.before.push_str("${");
        secret.after.push('}');
    } else {
        secret.before.push('$');
    }
    secret
}

/// The innermost quote around a piece of the line.
fn quote(script: &Script, start: usize, end: usize) -> Option<Quote> {
    let holds = |span: Span| span.start <= start && end <= span.end;
    let item = script.items.iter().find(|i| holds(i.span))?;
    match &item.kind {
        ItemKind::Word(word) => inside(&word.parts, start, end),
        ItemKind::Arith { inner, .. } => inside(inner, start, end),
        _ => None,
    }
}

fn inside(parts: &[Part], start: usize, end: usize) -> Option<Quote> {
    let part = parts
        .iter()
        .find(|p| p.span.start <= start && end <= p.span.end)?;
    let span = part.span;
    let own = |open: &'static str, close: &'static str, closed: bool| {
        let inner = Span::new(
            span.start + open.len(),
            if closed { span.end - 1 } else { span.end },
        );
        Some(Quote {
            open,
            close,
            outer: span,
            inner,
        })
    };
    match &part.kind {
        PartKind::Single { closed } => own("'", "'", *closed),
        PartKind::Dollar { closed } => own("$'", "'", *closed),
        PartKind::Double { parts, closed } => {
            let deep = parts
                .iter()
                .find(|p| p.span.start <= start && end <= p.span.end)
                .filter(|p| matches!(p.kind, PartKind::Subst { .. } | PartKind::Param { .. }));
            match deep {
                Some(deep) => inside(std::slice::from_ref(deep), start, end),
                None => own("\"", "\"", *closed),
            }
        }
        PartKind::Subst { script, .. } => quote(script, start, end),
        PartKind::Param { inner, .. } | PartKind::Arith { inner, .. } => inside(inner, start, end),
        _ => None,
    }
}
