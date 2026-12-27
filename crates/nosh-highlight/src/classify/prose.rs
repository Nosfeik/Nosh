//! Addresses and URLs inside a longer text: `echo '10.10.10.5 target.htb'`,
//! `tcpdump 'host 10.10.14.3'`, the code of a `python3 -c`. Only what cannot
//! be anything else is taken out of it.

use super::{Mark, Subject, add, target, url};
use nosh_spec::ValueKind;

/// Texts longer than this are data, not something one reads.
const LONGEST: usize = 16 * 1024;

pub fn classify(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    let holds = text.len() <= LONGEST
        && text.len() > 6
        && text.contains(['.', ':'])
        && text.contains([
            ' ', '\t', '\n', '"', '\'', '(', ',', ';', '<', '>', '|', '=',
        ]);
    if !holds {
        return None;
    }
    let part = |c: char| c.is_alphanumeric() || "._:/-@%?&=#+~*$\u{FFFC}".contains(c);
    let mut marks = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let rest = &text[at..];
        let Some(start) = rest.find(part) else { break };
        let from = at + start;
        let length = text[from..].find(|c| !part(c)).unwrap_or(text.len() - from);
        let word = text[from..from + length].trim_end_matches(['.', ':', ',', '?']);
        let before = text[..from].chars().next_back();
        let after = text[from + word.len()..].chars().next();
        if let Some(found) = one(subject, word, before, after) {
            add(&mut marks, from, found);
        }
        at = from + length;
    }
    (!marks.is_empty()).then_some(marks)
}

fn one(
    subject: &Subject<'_>,
    word: &str,
    before: Option<char>,
    after: Option<char>,
) -> Option<Vec<Mark>> {
    if word.len() < 4 || !word.contains(['.', ':']) {
        return None;
    }
    let inner = subject.with(word, ValueKind::Any);
    if word.contains("://") {
        return url::classify(&inner);
    }
    if let Some(marks) = target::device(&inner).or_else(|| target::address(&inner)) {
        return Some(marks);
    }
    // A name alone, between blanks or quotes: `os.system(` is no host.
    let edge =
        |c: Option<char>| c.is_none_or(|c| c.is_whitespace() || matches!(c, '"' | '\'' | ','));
    if !(edge(before) && edge(after)) || word.contains('=') {
        return None;
    }
    target::domain(&inner)
}
