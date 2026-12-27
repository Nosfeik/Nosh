//! `Name: value`, for the options that take an HTTP header, and for what looks
//! like one after `-H`.

use super::{Mark, Subject, add, classify as again, credentials};
use nosh_spec::ValueKind;

/// Headers known by themselves, for the tools that have no spec.
const KNOWN: &[&str] = &[
    "accept",
    "accept-encoding",
    "accept-language",
    "authorization",
    "cache-control",
    "connection",
    "content-length",
    "content-type",
    "cookie",
    "forwarded",
    "host",
    "if-modified-since",
    "origin",
    "proxy-authorization",
    "range",
    "referer",
    "transfer-encoding",
    "user-agent",
];

/// What goes before the secret in `Authorization`.
const SCHEMES: &[&str] = &[
    "Basic",
    "Bearer",
    "Digest",
    "Negotiate",
    "NTLM",
    "Token",
    "ApiKey",
    "AWS4-HMAC-SHA256",
];

pub fn classify(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    if subject.hint != ValueKind::Header && !looks(subject) {
        return None;
    }
    // ffuf and curl also take a file of them.
    if text.starts_with('@') {
        return None;
    }
    let Some(sign) = text.find(':') else {
        return subject.whole("header");
    };
    let name = &text[..sign];
    let value = text[sign + 1..].trim_start();
    let from = text.len() - value.len();
    let mut marks = vec![
        Mark::new(0, sign, "header"),
        Mark::new(sign, sign + 1, "url.sign"),
    ];
    if value.is_empty() {
        return Some(marks);
    }
    let lower = name.to_ascii_lowercase();
    if matches!(lower.as_str(), "cookie" | "set-cookie") {
        add(&mut marks, from, credentials::cookie(value));
        return Some(marks);
    }
    if matches!(lower.as_str(), "authorization" | "proxy-authorization")
        || credentials::secret_name(name)
        || lower.ends_with("-key")
    {
        // `Bearer` says what it is; the rest is nobody's business.
        let scheme = SCHEMES
            .iter()
            .find(|s| {
                value
                    .get(..s.len())
                    .is_some_and(|v| v.eq_ignore_ascii_case(s))
                    && value[s.len()..].starts_with(' ')
            })
            .map_or(0, |s| s.len() + 1);
        if scheme > 0 {
            marks.push(Mark::new(from, from + scheme, "header"));
        }
        marks.push(Mark::new(from + scheme, text.len(), "secret"));
        return Some(marks);
    }
    let hint = match lower.as_str() {
        "host" | "x-forwarded-for" | "x-real-ip" | "x-forwarded-host" | "x-originating-ip" => {
            ValueKind::Host
        }
        "origin" | "referer" => ValueKind::Url,
        _ => ValueKind::Text,
    };
    // The placeholders are left to whoever called us: they go last.
    add(&mut marks, from, again(&subject.with(value, hint)));
    Some(marks)
}

fn looks(subject: &Subject<'_>) -> bool {
    if !matches!(subject.option, Some("-H" | "--header" | "--headers"))
        || !matches!(subject.hint, ValueKind::Any | ValueKind::Text)
    {
        return false;
    }
    subject.text.split_once(':').is_some_and(|(name, value)| {
        let lower = name.to_ascii_lowercase();
        value.starts_with(' ') && (KNOWN.contains(&lower.as_str()) || lower.starts_with("x-"))
    })
}
