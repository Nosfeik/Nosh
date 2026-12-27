//! What was typed in a picker, taken apart.
//!
//! Words are separated by blanks and all of them have to match, in any order:
//! `raft med !lower` is "raft" and "med", loosely, and not "lower".
//!
//! | Written | It has to |
//! |---|---|
//! | `raft` | have those letters, in that order |
//! | `'raft` | have exactly that |
//! | `^raft` | start with it |
//! | `.txt$` | end with it |
//! | `!raft` | not have it |
//! | `dos\ palabras` | have a blank in the middle |
//!
//! Capitals count only in a word that has one, and accents only in a letter
//! that was typed with its own.

use crate::fold::fold;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    Loose,
    Exact,
    Start,
    End,
    Whole,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    /// In small letters, unless `case`.
    pub text: Vec<char>,
    pub how: How,
    pub negated: bool,
    /// Capitals are told apart.
    pub case: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Query {
    pub terms: Vec<Term>,
}

impl Query {
    pub fn parse(text: &str) -> Self {
        Self {
            terms: words(text).iter().filter_map(|w| Term::parse(w)).collect(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.terms.is_empty()
    }

    /// Whether whatever matches this one matched `old` too, so that only what
    /// `old` left has to be looked at.
    pub fn narrows(&self, old: &Self) -> bool {
        if old.terms.len() > self.terms.len() {
            return false;
        }
        old.terms.iter().zip(&self.terms).all(|(old, new)| {
            old == new
                || (!old.negated
                    && !new.negated
                    && old.how == new.how
                    && old.how != How::Whole
                    && old.case == new.case
                    && match old.how {
                        How::End => new.text.ends_with(&old.text),
                        _ => new.text.starts_with(&old.text),
                    })
        })
    }
}

impl Term {
    fn parse(word: &str) -> Option<Self> {
        let (negated, rest) = match word.strip_prefix('!') {
            Some(rest) => (true, rest),
            None => (false, word),
        };
        let (exact, rest) = match rest.strip_prefix('\'') {
            Some(rest) => (true, rest),
            None => (negated, rest),
        };
        let (start, rest) = match rest.strip_prefix('^') {
            Some(rest) if !rest.is_empty() => (true, rest),
            _ => (false, rest),
        };
        let (end, rest) = match rest.strip_suffix('$') {
            Some(rest) if !rest.is_empty() => (true, rest),
            _ => (false, rest),
        };
        if rest.is_empty() {
            return None;
        }
        let case = rest.chars().any(char::is_uppercase);
        Some(Self {
            text: rest
                .chars()
                .map(|c| if case { c } else { fold(c, false) })
                .collect(),
            how: match (start, end, exact) {
                (true, true, _) => How::Whole,
                (true, false, _) => How::Start,
                (false, true, _) => How::End,
                (false, false, true) => How::Exact,
                (false, false, false) => How::Loose,
            },
            negated,
            case,
        })
    }
}

/// Splits on blanks; a backslash keeps the one after it.
fn words(text: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        let word = match words.last_mut() {
            Some(word) => word,
            None => break,
        };
        match c {
            '\\' => match chars.next() {
                Some(' ') => word.push(' '),
                Some(next) => word.extend(['\\', next]),
                None => word.push('\\'),
            },
            c if c.is_whitespace() => words.push(String::new()),
            c => word.push(c),
        }
    }
    words.retain(|w| !w.is_empty());
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(text: &str) -> Vec<String> {
        Query::parse(text)
            .terms
            .iter()
            .map(|t| {
                format!(
                    "{}{:?}{} {}",
                    if t.negated { "not " } else { "" },
                    t.how,
                    if t.case { " Aa" } else { "" },
                    t.text.iter().collect::<String>()
                )
            })
            .collect()
    }

    #[test]
    fn each_mark_means_something() {
        for (text, want) in [
            ("", &[][..]),
            ("  ", &[]),
            ("raft med", &["Loose raft", "Loose med"]),
            (
                "'raft ^/usr .txt$",
                &["Exact raft", "Start /usr", "End .txt"],
            ),
            (
                "^a$ !b !^c !d$",
                &["Whole a", "not Exact b", "not Start c", "not End d"],
            ),
            ("Raft", &["Loose Aa Raft"]),
            (r"dos\ palabras a\b", &["Loose dos palabras", r"Loose a\b"]),
            // Marks alone are still being written.
            ("! ' ^ $", &["Loose ^", "Loose $"]),
            ("Ñandú", &["Loose Aa Ñandú"]),
        ] {
            assert_eq!(show(text), want, "{text:?}");
        }
    }

    #[test]
    fn typing_more_narrows() {
        let narrows = |new: &str, old: &str| Query::parse(new).narrows(&Query::parse(old));
        assert!(narrows("raft", "raf"));
        assert!(narrows("raft med", "raft"));
        assert!(narrows("raft med", "raft m"));
        assert!(narrows("raft !low", "raft"));
        assert!(!narrows("raft !low", "raft !lo"), "it lets more through");
        assert!(!narrows("raf", "raft"));
        assert!(!narrows("Raft", "raf"));
        assert!(!narrows("^raft$", "^raf$"));
        assert!(narrows("x.txt$", ".txt$"));
    }
}
