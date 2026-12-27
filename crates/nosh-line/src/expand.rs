//! Words and what is inside them: quotes, escapes, expansions, globs.

use crate::parser::{Reader, Until};
use crate::{Part, PartKind, Script, Span, Subst, Word};

/// `$( $( $( ...` stops being followed at this depth, and the rest is read as
/// plain text: a pasted wall of brackets must not take the daemon down.
const DEEPEST: u32 = 24;
/// How far ahead a closing `]` or `}` is looked for.
const LOOK_AHEAD: usize = 512;

/// How a word reads where it stands.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Mode {
    /// `(` may start the word: it is a glob group, not a subshell.
    pub paren: bool,
    /// `name=` may be followed by an array, and `~` counts after `=` and `:`.
    pub assign: bool,
}

/// The length of `name=`, `name+=` or `name[key]=` at the start of `text`.
pub fn assignment(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    if !matches!(bytes.first(), Some(b'a'..=b'z' | b'A'..=b'Z' | b'_')) {
        return None;
    }
    let mut at = name_length(bytes);
    if bytes.get(at) == Some(&b'[') {
        at += bytes[at..].iter().position(|b| *b == b']')? + 1;
    }
    if bytes.get(at) == Some(&b'+') {
        at += 1;
    }
    (bytes.get(at) == Some(&b'=')).then_some(at + 1)
}

fn name_length(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
        .count()
}

fn literal(parts: &mut Vec<Part>, span: Span) {
    if let Some(Part {
        span: last,
        kind: PartKind::Literal,
    }) = parts.last_mut()
        && last.end == span.start
    {
        last.end = span.end;
        return;
    }
    parts.push(Part {
        span,
        kind: PartKind::Literal,
    });
}

impl Reader<'_> {
    pub(crate) fn word(&mut self, mode: Mode) -> Word {
        let start = self.pos;
        let mut parts = Vec::new();
        let mut groups = 0u32;
        // The commas and closing braces that belong to a `{a,b}` ahead.
        let mut braces: Vec<Span> = Vec::new();
        while let Some(c) = self.peek() {
            let at = self.pos;
            if let Some(found) = braces.iter().position(|s| s.start == at) {
                let span = braces.swap_remove(found);
                self.pos = span.end;
                parts.push(Part {
                    span,
                    kind: PartKind::Brace,
                });
                continue;
            }
            match c {
                b' ' | b'\t' | b'\n' | b';' | b'&' => break,
                b'|' if groups == 0 => break,
                b'|' => self.simple(&mut parts, 1, PartKind::Glob),
                b'<' | b'>' => {
                    if let Some(length) = self.numeric_glob() {
                        self.simple(&mut parts, length, PartKind::Glob);
                    } else if self.at(1) == Some(b'(') {
                        let kind = if c == b'<' { Subst::In } else { Subst::Out };
                        parts.push(self.substitution(2, kind));
                    } else {
                        break;
                    }
                }
                b'=' if at == start && self.at(1) == Some(b'(') => {
                    parts.push(self.substitution(2, Subst::File));
                }
                b'(' => {
                    let begins = at == start && !mode.paren;
                    let array = mode.assign
                        && at > start
                        && assignment(self.slice(start, at)) == Some(at - start);
                    // `name()` defines a function; no glob is empty.
                    if begins || array || self.empty_parens() {
                        break;
                    }
                    groups += 1;
                    self.simple(&mut parts, 1, PartKind::Glob);
                }
                b')' if groups > 0 => {
                    groups -= 1;
                    self.simple(&mut parts, 1, PartKind::Glob);
                }
                b')' => break,
                b'\\' => self.escape(&mut parts),
                b'\'' => {
                    let end = self.find(at + 1, b'\'', false);
                    self.quoted(&mut parts, end, |closed| PartKind::Single { closed });
                }
                b'"' => parts.push(self.double()),
                b'$' => self.dollar(&mut parts, false),
                b'`' => parts.push(self.backquote()),
                b'*' | b'?' => self.simple(&mut parts, 1, PartKind::Glob),
                b'[' => match self.bracket() {
                    Some(length) => self.simple(&mut parts, length, PartKind::Glob),
                    None => self.simple(&mut parts, 1, PartKind::Literal),
                },
                b'~' if self.tilde_counts(start, mode) => {
                    let name = self.b[at + 1..self.end]
                        .iter()
                        .take_while(|b| b.is_ascii_alphanumeric() || b"_-.+".contains(b))
                        .count();
                    self.simple(&mut parts, 1 + name, PartKind::Tilde);
                }
                b'{' => {
                    let found = self.brace_expansion();
                    if found.is_empty() {
                        self.simple(&mut parts, 1, PartKind::Literal);
                    } else {
                        braces.extend(found);
                    }
                }
                b'!' => match self.history(false) {
                    Some(length) => self.simple(&mut parts, length, PartKind::History),
                    None => self.simple(&mut parts, 1, PartKind::Literal),
                },
                _ => {
                    let plain = self.b[at..self.end]
                        .iter()
                        .take_while(|b| !b" \t\n;&|<>()\\'\"$`*?[~{},.!".contains(b))
                        .count();
                    self.simple(&mut parts, plain.max(1), PartKind::Literal);
                }
            }
        }
        Word {
            span: Span::new(start, self.pos),
            parts,
        }
    }

    fn simple(&mut self, parts: &mut Vec<Part>, length: usize, kind: PartKind) {
        let span = Span::new(self.pos, self.pos + length);
        self.pos = span.end;
        if kind == PartKind::Literal {
            literal(parts, span);
        } else {
            parts.push(Part { span, kind });
        }
    }

    fn escape(&mut self, parts: &mut Vec<Part>) {
        let next = self.slice(self.pos + 1, self.end).chars().next();
        let length = 1 + next.map_or(0, char::len_utf8);
        self.simple(parts, length, PartKind::Escape);
    }

    /// A quote without anything special inside, from `self.pos` to `end`.
    fn quoted(
        &mut self,
        parts: &mut Vec<Part>,
        end: Option<usize>,
        kind: impl FnOnce(bool) -> PartKind,
    ) {
        let span = Span::new(self.pos, end.map_or(self.end, |e| e + 1));
        self.pos = span.end;
        parts.push(Part {
            span,
            kind: kind(end.is_some()),
        });
    }

    /// The next `wanted` from `from` on, optionally jumping over escapes.
    fn find(&self, from: usize, wanted: u8, escapes: bool) -> Option<usize> {
        let mut at = from;
        while at < self.end {
            match self.b[at] {
                b if b == wanted => return Some(at),
                b'\\' if escapes => at += 2,
                _ => at += 1,
            }
        }
        None
    }

    fn double(&mut self) -> Part {
        let start = self.pos;
        self.pos += 1;
        let mut parts = Vec::new();
        let mut closed = false;
        while let Some(c) = self.peek() {
            match c {
                b'"' => {
                    self.pos += 1;
                    closed = true;
                    break;
                }
                b'\\' if self.at(1).is_none_or(|n| b"$`\"\\\n".contains(&n)) => {
                    self.escape(&mut parts);
                }
                b'$' => self.dollar(&mut parts, true),
                b'`' => parts.push(self.backquote()),
                b'!' => match self.history(true) {
                    Some(length) => self.simple(&mut parts, length, PartKind::History),
                    None => self.simple(&mut parts, 1, PartKind::Literal),
                },
                _ => {
                    let plain = self.b[self.pos..self.end]
                        .iter()
                        .take_while(|b| !b"\"\\$`!".contains(b))
                        .count();
                    self.simple(&mut parts, plain.max(1), PartKind::Literal);
                }
            }
        }
        Part {
            span: Span::new(start, self.pos),
            kind: PartKind::Double { parts, closed },
        }
    }

    /// Everything that starts with `$`.
    fn dollar(&mut self, parts: &mut Vec<Part>, quoted: bool) {
        let start = self.pos;
        match self.at(1) {
            Some(b'\'') if !quoted => {
                let end = self.find(start + 2, b'\'', true);
                self.quoted(parts, end, |closed| PartKind::Dollar { closed });
            }
            Some(b'(') => {
                if self.at(2) == Some(b'(')
                    && self.depth < DEEPEST
                    && let Some(end) = self.arith_end(start + 3)
                {
                    parts.push(self.arith(3, end, 2));
                } else if self.depth < DEEPEST {
                    parts.push(self.substitution(2, Subst::Command));
                } else {
                    self.simple(parts, 2, PartKind::Literal);
                }
            }
            Some(b'[') if self.depth < DEEPEST => {
                let end = self.find(start + 2, b']', true);
                parts.push(self.arith(2, Arith::from(end), 1));
            }
            Some(b'{') if self.depth < DEEPEST => parts.push(self.braced(quoted)),
            Some(_) => {
                let bytes = &self.b[..self.end];
                let mut at = start + 1;
                // `$#name`, `$+name`, `$=name`, `$~name`, `$^name`
                if b"#+=~^".contains(&bytes[at])
                    && bytes
                        .get(at + 1)
                        .is_some_and(|b| b.is_ascii_alphabetic() || *b == b'_')
                {
                    at += 1;
                }
                let length = parameter_length(&bytes[at..]);
                if length == 0 {
                    self.simple(parts, 1, PartKind::Literal);
                    return;
                }
                let name = Span::new(at, at + length);
                let named = bytes[at].is_ascii_alphabetic() || bytes[at] == b'_';
                self.pos = name.end;
                if named
                    && self.peek() == Some(b'[')
                    && let Some(length) = self.bracket()
                {
                    self.pos += length;
                }
                parts.push(Part {
                    span: Span::new(start, self.pos),
                    kind: PartKind::Param {
                        name,
                        braced: false,
                        closed: true,
                        inner: Vec::new(),
                    },
                });
            }
            None => self.simple(parts, 1, PartKind::Literal),
        }
    }

    /// `${...}`
    fn braced(&mut self, quoted: bool) -> Part {
        let start = self.pos;
        self.pos += 2;
        self.depth += 1;
        if self.peek() == Some(b'(')
            && let Some(end) = self.find(self.pos, b')', false)
        {
            self.pos = end + 1;
        }
        while self.peek().is_some_and(|b| b"^=~+".contains(&b))
            || (self.peek() == Some(b'#') && self.at(1) != Some(b'}'))
        {
            self.pos += 1;
        }
        let length = parameter_length(&self.b[self.pos..self.end]);
        let name = Span::new(self.pos, self.pos + length);
        self.pos = name.end;
        let mut inner = Vec::new();
        let mut closed = false;
        while let Some(c) = self.peek() {
            match c {
                b'}' => {
                    self.pos += 1;
                    closed = true;
                    break;
                }
                b'\\' => self.escape(&mut inner),
                b'\'' if !quoted => {
                    let end = self.find(self.pos + 1, b'\'', false);
                    self.quoted(&mut inner, end, |closed| PartKind::Single { closed });
                }
                b'"' => inner.push(self.double()),
                b'$' => self.dollar(&mut inner, quoted),
                b'`' => inner.push(self.backquote()),
                _ => self.pos += 1,
            }
        }
        inner.retain(|p| p.kind != PartKind::Literal);
        self.depth -= 1;
        Part {
            span: Span::new(start, self.pos),
            kind: PartKind::Param {
                name,
                braced: true,
                closed,
                inner,
            },
        }
    }

    /// `$(`, `<(`, `>(`, `=(`: `skip` bytes, then a script until `)`.
    fn substitution(&mut self, skip: usize, kind: Subst) -> Part {
        let start = self.pos;
        self.pos += skip;
        self.depth += 1;
        let script = if self.depth <= DEEPEST {
            self.script(Until::Paren)
        } else {
            self.pos = self.end;
            Script::default()
        };
        self.depth -= 1;
        let closed = self.peek() == Some(b')');
        if closed {
            self.pos += 1;
        }
        Part {
            span: Span::new(start, self.pos),
            kind: PartKind::Subst {
                kind,
                script: Box::new(script),
                closed,
            },
        }
    }

    fn backquote(&mut self) -> Part {
        let start = self.pos;
        let close = self.find(start + 1, b'`', true);
        let outer = self.end;
        self.end = close.unwrap_or(outer);
        self.pos += 1;
        self.depth += 1;
        let script = if self.depth <= DEEPEST {
            self.script(Until::End)
        } else {
            Script::default()
        };
        self.depth -= 1;
        self.end = outer;
        self.pos = close.map_or(outer, |c| c + 1);
        Part {
            span: Span::new(start, self.pos),
            kind: PartKind::Subst {
                kind: Subst::Backquote,
                script: Box::new(script),
                closed: close.is_some(),
            },
        }
    }

    /// An arithmetic expansion: `open` bytes of opening, `close` of closing.
    pub(crate) fn arith(&mut self, open: usize, end: Arith, close: usize) -> Part {
        let start = self.pos;
        let outer = self.end;
        let (stop, closed) = match end {
            Arith::Closed(at) => (at, true),
            Arith::Open => (outer, false),
        };
        let inner = self.expansions(Span::new(start + open, stop));
        self.pos = if closed { stop + close } else { outer };
        Part {
            span: Span::new(start, self.pos),
            kind: PartKind::Arith { inner, closed },
        }
    }

    /// The expansions in a stretch where nothing else means anything: an
    /// arithmetic, a here-document. Leaves the reader where it was.
    pub(crate) fn expansions(&mut self, span: Span) -> Vec<Part> {
        let (pos, end) = (self.pos, self.end);
        self.pos = span.start;
        self.end = span.end;
        self.depth += 1;
        let mut inner = Vec::new();
        while let Some(c) = self.peek() {
            match c {
                b'\\' => self.pos = (self.pos + 2).min(self.end),
                b'$' => self.dollar(&mut inner, true),
                b'`' => inner.push(self.backquote()),
                _ => self.pos += 1,
            }
        }
        inner.retain(|p| p.kind != PartKind::Literal);
        self.depth -= 1;
        self.pos = pos;
        self.end = end;
        inner
    }

    /// Where the `))` of an arithmetic that starts at `from` is; `None` when
    /// it turns out to be a subshell inside a substitution.
    pub(crate) fn arith_end(&self, from: usize) -> Option<Arith> {
        let mut open = 0u32;
        let mut at = from;
        while at < self.end {
            match self.b[at] {
                b'\\' => at += 1,
                b'(' => open += 1,
                b')' if open > 0 => open -= 1,
                b')' => {
                    return match self.b[..self.end].get(at + 1) {
                        Some(b')') => Some(Arith::Closed(at)),
                        Some(_) => None,
                        // `$((1 + 2)` while the last one is being typed.
                        None => Some(Arith::Open),
                    };
                }
                _ => {}
            }
            at += 1;
        }
        Some(Arith::Open)
    }

    /// `<1-9>`, `<->`: its length.
    pub(crate) fn numeric_glob(&self) -> Option<usize> {
        if self.peek() != Some(b'<') {
            return None;
        }
        let rest = &self.b[self.pos + 1..self.end];
        let low = rest.iter().take_while(|b| b.is_ascii_digit()).count();
        if rest.get(low) != Some(&b'-') {
            return None;
        }
        let high = rest[low + 1..]
            .iter()
            .take_while(|b| b.is_ascii_digit())
            .count();
        (rest.get(low + 1 + high) == Some(&b'>')).then_some(low + high + 3)
    }

    /// Whether the `(` here is followed by its `)` at once.
    pub(crate) fn empty_parens(&self) -> bool {
        self.b[self.pos + 1..self.end]
            .iter()
            .find(|b| !b" \t".contains(b))
            == Some(&b')')
    }

    /// The length of a `[...]` that closes within the word.
    fn bracket(&self) -> Option<usize> {
        let stop = self.end.min(self.pos + LOOK_AHEAD);
        let rest = &self.b[self.pos..stop];
        // The first character can be a `]` that does not close: `[]a]`.
        let first = 1 + usize::from(matches!(rest.get(1), Some(b'^' | b'!')));
        rest.iter()
            .enumerate()
            .skip(first + 1)
            .take_while(|(_, b)| !b" \t\n'\"`;|&<>".contains(b))
            .find(|(_, b)| **b == b']')
            .map(|(at, _)| at + 1)
    }

    fn tilde_counts(&self, start: usize, mode: Mode) -> bool {
        self.pos == start || (mode.assign && matches!(self.b[self.pos - 1], b'=' | b':'))
    }

    /// The signs of the `{a,b}` or `{1..9}` that starts here; none when the
    /// brace is just a brace.
    fn brace_expansion(&self) -> Vec<Span> {
        let stop = self.end.min(self.pos + LOOK_AHEAD);
        let mut found = vec![Span::new(self.pos, self.pos + 1)];
        let mut open = 0u32;
        let mut at = self.pos + 1;
        while at < stop {
            match self.b[at] {
                b' ' | b'\t' | b'\n' | b';' | b'&' | b'|' | b'<' | b'>' | b'(' | b')' => break,
                b'\\' => at += 1,
                quote @ (b'\'' | b'"') => match self.find(at + 1, quote, quote == b'"') {
                    Some(end) => at = end,
                    None => break,
                },
                b'$' if self.b[..stop].get(at + 1) == Some(&b'{') => {
                    match self.find(at + 2, b'}', true) {
                        Some(end) => at = end,
                        None => break,
                    }
                }
                b'{' => open += 1,
                b'}' if open > 0 => open -= 1,
                b'}' if found.len() > 1 => {
                    found.push(Span::new(at, at + 1));
                    return found;
                }
                b'}' => break,
                b',' if open == 0 => found.push(Span::new(at, at + 1)),
                b'.' if open == 0 && self.b[..stop].get(at + 1) == Some(&b'.') => {
                    found.push(Span::new(at, at + 2));
                    at += 1;
                }
                _ => {}
            }
            at += 1;
        }
        Vec::new()
    }

    /// The length of the history reference that starts here.
    fn history(&self, quoted: bool) -> Option<usize> {
        if !self.opts.history {
            return None;
        }
        let rest = &self.b[self.pos + 1..self.end];
        let taken = |from: usize, wanted: &dyn Fn(u8) -> bool| {
            rest[from..].iter().take_while(|b| wanted(**b)).count()
        };
        let event = match rest.first()? {
            b'"' if quoted => return None,
            b'!' | b'$' | b'^' | b'*' | b'#' => 1,
            b'-' => match taken(1, &|b| b.is_ascii_digit()) {
                0 => return None,
                digits => 1 + digits,
            },
            b'0'..=b'9' => taken(0, &|b| b.is_ascii_digit()),
            b'?' => 1 + taken(1, &|b| !b"? \t\n\"".contains(&b)),
            b if b.is_ascii_alphabetic() || b"_./".contains(b) => {
                taken(0, &|b| b.is_ascii_alphanumeric() || b"_./-".contains(&b))
            }
            _ => return None,
        };
        let mut length = event;
        while rest.get(length) == Some(&b':') {
            match taken(length + 1, &|b| {
                b.is_ascii_alphanumeric() || b"$^*-&".contains(&b)
            }) {
                0 => break,
                more => length += 1 + more,
            }
        }
        // `!?` stops at a byte, which can be inside a longer character.
        let mut end = self.pos + 1 + length;
        while !self.src.is_char_boundary(end) {
            end += 1;
        }
        Some(end - self.pos)
    }
}

/// Where an arithmetic ends.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Arith {
    Closed(usize),
    Open,
}

impl From<Option<usize>> for Arith {
    fn from(end: Option<usize>) -> Self {
        end.map_or(Self::Open, Self::Closed)
    }
}

/// The length of a parameter's name: a word, a number or a single sign.
fn parameter_length(bytes: &[u8]) -> usize {
    match bytes.first() {
        Some(b'0'..=b'9') => bytes.iter().take_while(|b| b.is_ascii_digit()).count(),
        Some(b) if b.is_ascii_alphabetic() || *b == b'_' => name_length(bytes),
        Some(b) if b"?$!*@-#".contains(b) => 1,
        _ => 0,
    }
}
