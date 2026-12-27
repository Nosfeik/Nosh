//! URLs, whole or without their scheme, and shares: `//host/share`.

use super::{Mark, Subject, add, target};
use nosh_line::HOLE;
use nosh_spec::ValueKind;

pub fn classify(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    if let Some(at) = text.find("://") {
        let scheme = &text[..at];
        let good = scheme.starts_with(|c: char| c.is_ascii_alphabetic() || c == HOLE)
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.' | HOLE));
        // More words after it: that is a text that has a URL.
        if !good || text.contains(char::is_whitespace) {
            return None;
        }
        let mut marks = vec![Mark::new(0, at + 3, "url.scheme")];
        rest(text, at + 3, &mut marks);
        target::mine(subject, text, &mut marks);
        return Some(marks);
    }
    // `curl target.htb/login?x=1`
    if subject.hint == ValueKind::Url && !text.contains(char::is_whitespace) {
        let end = text.find(['/', '?', '#']).unwrap_or(text.len());
        let host = &text[..end];
        let from = host.rfind('@').map_or(0, |at| at + 1);
        let bare = &host[from..][..target::host_end(&host[from..])];
        let known = target::ip(bare).is_some()
            || target::name(bare, false)
            || (bare == "localhost")
            || (bare.contains(HOLE) && target::name(bare, true));
        if known {
            let mut marks = Vec::new();
            rest(text, 0, &mut marks);
            target::mine(subject, text, &mut marks);
            return Some(marks);
        }
    }
    None
}

/// `//10.10.10.5/share`, `\\10.10.10.5\share`, `\\host\pipe\x`
pub fn share(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    let sign = ["//", "\\\\"].iter().find(|s| text.starts_with(**s))?;
    let sure = *sign == "\\\\" || subject.kind == "unc";
    let rest = &text[2..];
    let end = rest.find(['/', '\\']).unwrap_or(rest.len());
    let host = &rest[..end];
    // `user@` or a port may go with it.
    let bare = &host[..target::host_end(host)];
    let known = target::ip(bare).is_some() || target::name(bare, sure);
    if !(known || bare.contains(HOLE)) || rest[end..].starts_with("//") {
        return None;
    }
    let mut marks = vec![Mark::new(0, 2, "url.sign")];
    let kinds = target::ip(bare).unwrap_or_else(|| vec![Mark::new(0, bare.len(), "domain")]);
    add(&mut marks, 2, kinds);
    add(
        &mut marks,
        2 + bare.len(),
        target::after(&host[bare.len()..]),
    );
    if end < rest.len() {
        marks.push(Mark::new(2 + end, text.len(), "url.path"));
    }
    target::mine(subject, text, &mut marks);
    Some(marks)
}

/// Everything after the scheme.
fn rest(text: &str, from: usize, marks: &mut Vec<Mark>) {
    let end = from
        + text[from..]
            .find(['/', '?', '#'])
            .unwrap_or(text.len() - from);
    authority(&text[from..end], from, marks);
    let mut at = end;
    if text[at..].starts_with('/') {
        let end = at + text[at..].find(['?', '#']).unwrap_or(text.len() - at);
        marks.push(Mark::new(at, end, "url.path"));
        at = end;
    }
    if text[at..].starts_with('?') {
        let end = at + text[at..].find('#').unwrap_or(text.len() - at);
        marks.push(Mark::new(at, at + 1, "url.sign"));
        add(marks, at + 1, query(&text[at + 1..end]));
        at = end;
    }
    if at < text.len() {
        marks.push(Mark::new(at, text.len(), "url.fragment"));
    }
}

fn authority(text: &str, from: usize, marks: &mut Vec<Mark>) {
    let mut at = 0;
    if let Some(sign) = text.rfind('@') {
        add(marks, from, target::who(&text[..sign]));
        marks.push(Mark::new(from + sign, from + sign + 1, "user.sign"));
        at = sign + 1;
    }
    let host = &text[at..];
    let end = target::host_end(host);
    let kinds = target::ip(&host[..end]).unwrap_or_else(|| vec![Mark::new(0, end, "domain")]);
    add(marks, from + at, kinds);
    add(marks, from + at + end, target::after(&host[end..]));
}

/// `key=value&key=value`, of a URL or of a form.
pub fn query(text: &str) -> Vec<Mark> {
    let mut marks = Vec::new();
    let mut at = 0;
    for pair in text.split('&') {
        if at > 0 {
            marks.push(Mark::new(at - 1, at, "url.sign"));
        }
        let (key, value) = match pair.split_once('=') {
            Some((key, value)) => (key, Some(value)),
            None => (pair, None),
        };
        marks.push(Mark::new(at, at + key.len(), "url.key"));
        if let Some(value) = value {
            let sign = at + key.len();
            marks.push(Mark::new(sign, sign + 1, "url.sign"));
            let kind = if super::credentials::secret_name(key) {
                "secret"
            } else {
                "url.value"
            };
            marks.push(Mark::new(sign + 1, sign + 1 + value.len(), kind));
        }
        at += pair.len() + 1;
    }
    marks
}
