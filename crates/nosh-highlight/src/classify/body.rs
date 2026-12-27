//! What is sent: forms (`user=a&pass=b`) and JSON. The keys are told from the
//! values, and the passwords in them fade like any other.

use super::{Mark, Subject, add, credentials};
use nosh_spec::ValueKind;

pub fn classify(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    if !matches!(subject.hint, ValueKind::Any | ValueKind::Text) {
        return None;
    }
    let text = subject.text;
    if text.starts_with(['{', '[']) && text.contains('"') {
        return json(text);
    }
    if text.starts_with('/') && text.contains(':') && text.contains('=') {
        return login(text);
    }
    is_form(text).then(|| credentials::form(text))
}

/// Two pairs at least: one alone is a `NAME=value`.
fn is_form(text: &str) -> bool {
    text.contains('&')
        && text.contains('=')
        && !text.contains(char::is_whitespace)
        && text.split('&').all(|pair| {
            let key = pair.split('=').next().unwrap_or_default();
            !key.is_empty()
                && key
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"_-.[]%".contains(&b))
        })
}

/// `/login.php:user=^USER^&pass=^PASS^:F=incorrect`, as hydra has it.
fn login(text: &str) -> Option<Vec<Mark>> {
    let (path, rest) = text.split_once(':')?;
    let (form, condition) = rest.split_once(':').unwrap_or((rest, ""));
    if !(is_form(form) || form.contains("=^")) || path.contains(char::is_whitespace) {
        return None;
    }
    let at = path.len();
    let mut marks = vec![
        Mark::new(0, at, "url.path"),
        Mark::new(at, at + 1, "url.sign"),
    ];
    add(&mut marks, at + 1, credentials::form(form));
    if form.len() < rest.len() {
        let end = at + 1 + form.len();
        marks.push(Mark::new(end, end + 1, "url.sign"));
        marks.push(Mark::new(end + 1, end + 1 + condition.len(), "url.value"));
    }
    Some(marks)
}

/// Not a JSON parser: it only looks for strings, and for the `:` that says
/// that one is a key. It reads what is half written too.
fn json(text: &str) -> Option<Vec<Mark>> {
    let b = text.as_bytes();
    let mut marks = Vec::new();
    let mut hide = false;
    let mut at = 0;
    while at < b.len() {
        match b[at] {
            b'"' => {
                let start = at;
                at += 1;
                while at < b.len() && b[at] != b'"' {
                    at += if b[at] == b'\\' { 2 } else { 1 };
                }
                at = (at + 1).min(b.len());
                while !text.is_char_boundary(at) {
                    at += 1;
                }
                let colon = b[at..].iter().position(|c| !c.is_ascii_whitespace());
                let key = colon.is_some_and(|n| b[at + n] == b':');
                if key {
                    let name = text[start..at].trim_matches('"');
                    marks.push(Mark::new(start, at, "key"));
                    hide = credentials::secret_name(name);
                } else if hide {
                    marks.push(Mark::new(start, at, "secret"));
                    hide = false;
                }
            }
            b',' | b'}' | b'{' | b'[' => {
                hide = false;
                at += 1;
            }
            _ => at += 1,
        }
    }
    (!marks.is_empty()).then_some(marks)
}
