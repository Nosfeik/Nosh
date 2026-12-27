//! What is left: numbers with their unit, dates, UUIDs, and the long opaque
//! things (hexadecimal, base64) that a payload is made of.

use super::{Mark, Subject};
use nosh_spec::ValueKind;

pub fn classify(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    if text.contains(char::is_whitespace) {
        return None;
    }
    number(subject)
        .or_else(|| is_uuid(text).then(|| subject.whole("uuid"))?)
        .or_else(|| is_date(text).then(|| subject.whole("date"))?)
        .or_else(|| is_hex(text).then(|| subject.whole("hex"))?)
        .or_else(|| is_base64(text).then(|| subject.whole("base64"))?)
}

const UNITS: &[&str] = &[
    "%", "B", "G", "GB", "GiB", "K", "KB", "KiB", "M", "MB", "MiB", "T", "TB", "TiB", "c", "d",
    "days", "g", "gb", "h", "hours", "k", "kb", "m", "mb", "min", "mins", "minutes", "ms", "ns",
    "s", "sec", "seconds", "secs", "t", "us", "w", "x", "y",
];

/// `5000`, `10s`, `1.5GB`, `+10M`, `-7`, and lists: `200,301-302`.
fn number(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    if text.len() > 24 && subject.hint != ValueKind::Number {
        return None;
    }
    let mut marks = Vec::new();
    let mut at = 0;
    let list = subject.hint == ValueKind::Number;
    let pieces = text.split_inclusive(|c| list && matches!(c, ',' | '-' | ':'));
    for piece in pieces {
        let body = if list {
            piece.trim_end_matches([',', '-', ':'])
        } else {
            piece
        };
        if !body.is_empty() {
            let bare = body.trim_start_matches(['+', '-', '<', '>', '=']);
            let digits = bare
                .bytes()
                .take_while(|b| b.is_ascii_digit() || *b == b'.')
                .count();
            let unit = &bare[digits..];
            let start = at + body.len() - bare.len();
            if digits == 0
                || !bare.starts_with(|c: char| c.is_ascii_digit())
                || bare[..digits].matches('.').count() > 1
                || bare[..digits].ends_with('.')
                || !(unit.is_empty() || UNITS.binary_search(&unit).is_ok())
            {
                return None;
            }
            marks.push(Mark::new(at, start + digits, "number"));
            if !unit.is_empty() {
                marks.push(Mark::new(start + digits, at + body.len(), "number.unit"));
            }
        }
        if body.len() < piece.len() {
            marks.push(Mark::new(at + body.len(), at + piece.len(), "url.sign"));
        }
        at += piece.len();
    }
    (!marks.is_empty()).then_some(marks)
}

/// `550e8400-e29b-41d4-a716-446655440000`, also between braces.
fn is_uuid(text: &str) -> bool {
    let text = text
        .strip_prefix('{')
        .and_then(|t| t.strip_suffix('}'))
        .unwrap_or(text);
    text.len() == 36
        && text.bytes().enumerate().all(|(at, b)| match at {
            8 | 13 | 18 | 23 => b == b'-',
            _ => b.is_ascii_hexdigit(),
        })
}

/// `2026-12-26`, `2026/12/26`, `2026-12-26T10:00:00Z`
fn is_date(text: &str) -> bool {
    let b = text.as_bytes();
    if !(10..=35).contains(&b.len()) || !text.is_ascii() {
        return false;
    }
    let sign = b[4];
    let digits = |from: usize, to: usize| b[from..to].iter().all(u8::is_ascii_digit);
    let two = |from: usize| usize::from(b[from] - b'0') * 10 + usize::from(b[from + 1] - b'0');
    matches!(sign, b'-' | b'/')
        && b[7] == sign
        && digits(0, 4)
        && digits(5, 7)
        && digits(8, 10)
        && (1..=12).contains(&two(5))
        && (1..=31).contains(&two(8))
        && (b.len() == 10
            || (matches!(b[10], b'T' | b't' | b'_')
                && b[11..]
                    .iter()
                    .all(|c| c.is_ascii_digit() || b":.+-Z".contains(c))))
}

/// `0x41414141`, `\x90\x90`, `%41%42`, or many digits with no name.
fn is_hex(text: &str) -> bool {
    let all = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_hexdigit());
    if let Some(rest) = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X")) {
        return all(rest);
    }
    for sign in ["\\x", "%", "\\u"] {
        if text.starts_with(sign) && text.len() >= 6 {
            let size = if sign == "\\u" { 4 } else { 2 };
            return text.split(sign).skip(1).all(|p| p.len() == size && all(p));
        }
    }
    text.len() >= 24
        && text.len().is_multiple_of(2)
        && all(text)
        && text.bytes().any(|b| b.is_ascii_digit())
        && text.bytes().any(|b| b.is_ascii_alphabetic())
}

/// Only when it can hardly be anything else: a name can be long too, and a
/// path is made of the same letters.
pub fn is_base64(text: &str) -> bool {
    let body = text.trim_end_matches('=');
    let padding = text.len() - body.len();
    let clean = body
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"+/-_".contains(&b));
    if !clean || padding > 2 || !text.len().is_multiple_of(4) {
        return false;
    }
    if padding > 0 {
        return text.len() >= 12;
    }
    if text.len() < 24 || body.contains(['-', '_']) {
        return false;
    }
    // Letters big and small and numbers, all mixed.
    let (mut turns, mut digits, mut last) = (0, 0, b'a');
    for b in body.bytes() {
        turns += usize::from(b.is_ascii_uppercase() != last.is_ascii_uppercase());
        digits += usize::from(b.is_ascii_digit());
        last = b;
    }
    turns * 4 >= text.len() && digits > 0
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_list_is_sorted() {
        assert!(super::UNITS.is_sorted());
    }
}
