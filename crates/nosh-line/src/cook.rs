//! The text a program would get from a word, and the way back to the source.

use crate::{Part, PartKind, Span, Word};

/// Stands in cooked text for something only known when the line runs:
/// `http://$TARGET/` cooks to `http://<HOLE>/`.
pub const HOLE: char = '\u{FFFC}';

/// A word without its quotes and escapes.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cooked {
    pub text: String,
    /// For each byte of `text`, the piece of source it came from.
    map: Vec<Span>,
}

impl Cooked {
    /// Where a range of `text` is in the line.
    pub fn source(&self, start: usize, end: usize) -> Span {
        match (
            self.map.get(start),
            end.checked_sub(1).and_then(|e| self.map.get(e)),
        ) {
            (Some(first), Some(last)) if start < end => Span::new(first.start, last.end),
            _ => {
                let at = self
                    .map
                    .get(start)
                    .map(|s| s.start)
                    .or_else(|| self.map.last().map(|s| s.end))
                    .unwrap_or_default();
                Span::new(at, at)
            }
        }
    }

    /// Where a place in the line falls in `text`: the first byte that came
    /// from there or from later.
    pub fn offset(&self, source: usize) -> usize {
        self.map
            .iter()
            .position(|s| s.start >= source)
            .unwrap_or(self.text.len())
    }

    /// Whether some of it is only known when the line runs.
    pub fn has_holes(&self) -> bool {
        self.text.contains(HOLE)
    }

    /// Counts the places in the line from `by` bytes further on.
    pub fn shift(&mut self, by: usize) {
        for span in &mut self.map {
            span.start = span.start.saturating_sub(by);
            span.end = span.end.saturating_sub(by);
        }
    }

    fn copy(&mut self, src: &str, span: Span) {
        self.text.push_str(span.of(src));
        self.map
            .extend((span.start..span.end).map(|b| Span::new(b, b + 1)));
        if span.of(src).is_ascii() {
            return;
        }
        // A character of several bytes is one thing: every byte of it comes
        // from all of it, so that no range can cut it.
        let from = self.text.len() - span.len();
        let wide: Vec<(usize, usize)> = self.text[from..]
            .char_indices()
            .filter(|(_, c)| c.len_utf8() > 1)
            .map(|(i, c)| (from + i, c.len_utf8()))
            .collect();
        for (at, len) in wide {
            let whole = Span::new(self.map[at].start, self.map[at + len - 1].end);
            self.map[at..at + len].fill(whole);
        }
    }

    fn put(&mut self, c: char, from: Span) {
        self.text.push(c);
        self.map.extend(std::iter::repeat_n(from, c.len_utf8()));
    }

    fn part(&mut self, src: &str, part: &Part) {
        let span = part.span;
        match &part.kind {
            PartKind::Literal | PartKind::Glob | PartKind::Tilde | PartKind::Brace => {
                self.copy(src, span);
            }
            PartKind::Escape => {
                let kept = Span::new((span.start + 1).min(span.end), span.end);
                // A backslash before a newline joins the lines: nothing stays.
                if kept.of(src) != "\n"
                    && let Some(c) = kept.of(src).chars().next()
                {
                    self.put(c, span);
                }
            }
            PartKind::Single { closed } => {
                let end = if *closed { span.end - 1 } else { span.end };
                self.copy(src, Span::new(span.start + 1, end));
            }
            PartKind::Dollar { closed } => {
                let end = if *closed { span.end - 1 } else { span.end };
                self.ansi_c(src, Span::new(span.start + 2, end));
            }
            PartKind::Double { parts, .. } => {
                for part in parts {
                    self.part(src, part);
                }
            }
            PartKind::Param { .. }
            | PartKind::Subst { .. }
            | PartKind::Arith { .. }
            | PartKind::History => self.put(HOLE, span),
        }
    }

    fn ansi_c(&mut self, src: &str, span: Span) {
        let text = span.of(src);
        let mut chars = text.char_indices().peekable();
        while let Some((at, c)) = chars.next() {
            let from = span.start + at;
            if c != '\\' {
                self.put(c, Span::new(from, from + c.len_utf8()));
                continue;
            }
            let Some((_, next)) = chars.next() else { break };
            let mut end = from + 1 + next.len_utf8();
            let real = match next {
                'n' => '\n',
                't' => '\t',
                'r' => '\r',
                'e' | 'E' => '\u{1b}',
                'a' => '\u{7}',
                'x' => {
                    let digits: String = text[at + 2..]
                        .chars()
                        .take(2)
                        .take_while(char::is_ascii_hexdigit)
                        .collect();
                    for _ in 0..digits.len() {
                        chars.next();
                    }
                    end += digits.len();
                    u8::from_str_radix(&digits, 16).map_or('x', char::from)
                }
                other => other,
            };
            self.put(real, Span::new(from, end));
        }
    }
}

impl Word {
    pub fn cook(&self, src: &str) -> Cooked {
        let mut cooked = Cooked {
            text: String::with_capacity(self.span.len()),
            map: Vec::with_capacity(self.span.len()),
        };
        for part in &self.parts {
            cooked.part(src, part);
        }
        cooked
    }

    /// The text up to `at` only, for what is being completed.
    pub fn cook_until(&self, src: &str, at: usize) -> Cooked {
        let mut cooked = self.cook(src);
        let keep = cooked.offset(at);
        cooked.text.truncate(keep);
        cooked.map.truncate(keep);
        cooked
    }
}
