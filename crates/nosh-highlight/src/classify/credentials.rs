//! Users, and what should not be read over a shoulder: passwords and tokens.

use super::{Mark, Subject, target, url};
use crate::world::PathKind;
use nosh_line::HOLE;
use nosh_spec::ValueKind;

/// How the keys of known services begin, and how long they are at least.
const TOKENS: &[(&str, usize)] = &[
    ("ghp_", 30),
    ("gho_", 30),
    ("ghu_", 30),
    ("ghs_", 30),
    ("ghr_", 30),
    ("github_pat_", 30),
    ("glpat-", 20),
    ("xoxb-", 20),
    ("xoxp-", 20),
    ("xoxa-", 20),
    ("xoxr-", 20),
    ("xoxs-", 20),
    ("xapp-", 20),
    ("AKIA", 20),
    ("ASIA", 20),
    ("AIza", 35),
    ("ya29.", 20),
    ("sk-", 24),
    ("sk_live_", 20),
    ("sk_test_", 20),
    ("rk_live_", 20),
    ("npm_", 30),
    ("pypi-", 30),
    ("SG.", 30),
    ("hf_", 30),
    ("dop_v1_", 30),
    ("shpat_", 30),
    ("whsec_", 20),
    ("AGE-SECRET-KEY-", 30),
];

/// Something that is a secret by its look, wherever it is.
pub fn token(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    let word = |t: &str| {
        t.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.=/+".contains(&b))
    };
    let key = TOKENS
        .iter()
        .any(|(start, least)| text.len() >= *least && text.starts_with(start))
        && word(text);
    if key || json_web_token(text) || text.starts_with("-----BEGIN ") {
        return subject.whole("secret");
    }
    None
}

pub fn classify(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    if subject.kind == "cookie" {
        return Some(cookie(text));
    }
    // `nxc smb x -u users.txt -p passwords.txt`
    let file = |s: &Subject<'_>| s.path(s.expanded.unwrap_or(s.text)) == PathKind::File;
    match subject.hint {
        ValueKind::Password | ValueKind::User if file(subject) => {
            Some(super::path::found(text, text, true))
        }
        ValueKind::Password => {
            // A user and a password in one word, or the user alone: then the
            // tool asks for the password.
            if subject.kind == "credential" {
                return Some(user(text));
            }
            subject.whole("secret")
        }
        ValueKind::User => Some(user(text)),
        _ => None,
    }
}

/// `user%password` as in smbclient, `user:password` as in curl,
/// `user@domain`, `domain\user`.
fn user(text: &str) -> Vec<Mark> {
    if let Some(sign) = text.find('%') {
        let mut marks = target::who(&text[..sign]);
        marks.push(Mark::new(sign, text.len(), "secret"));
        return marks;
    }
    if let Some((name, domain)) = text.split_once('@')
        && !name.is_empty()
        && !name.contains(':')
        && target::name(domain, true)
    {
        let mut marks = target::who(name);
        let at = name.len();
        marks.push(Mark::new(at, at + 1, "user.sign"));
        marks.push(Mark::new(at + 1, text.len(), "domain"));
        return marks;
    }
    target::who(text)
}

/// `name=value; name=value`: what a cookie is worth is never shown.
pub fn cookie(text: &str) -> Vec<Mark> {
    let mut marks = Vec::new();
    let mut at = 0;
    for pair in text.split_inclusive(';') {
        let body = pair.trim_end_matches(';');
        let blank = body.len() - body.trim_start().len();
        let from = at + blank;
        match body[blank..].split_once('=') {
            Some((name, _)) => {
                let sign = from + name.len();
                marks.push(Mark::new(from, sign, "url.key"));
                marks.push(Mark::new(sign, sign + 1, "url.sign"));
                marks.push(Mark::new(sign + 1, at + body.len(), "secret"));
            }
            None => marks.push(Mark::new(from, at + body.len(), "secret")),
        }
        if body.len() < pair.len() {
            marks.push(Mark::new(at + body.len(), at + pair.len(), "url.sign"));
        }
        at += pair.len();
    }
    marks
}

/// `header.payload.signature`, the first two of them JSON in base64.
fn json_web_token(text: &str) -> bool {
    if !text.starts_with("eyJ") {
        return false;
    }
    let good = |p: &str| {
        p.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '=' | HOLE))
    };
    let mut parts = text.split('.');
    // While it is being typed, the first one is enough to know.
    parts.clone().all(good)
        && match (parts.next(), parts.next()) {
            (Some(first), None) => first.len() > 16,
            (_, Some(second)) => second.is_empty() || second.starts_with('e'),
            _ => false,
        }
}

/// Whether the value under this name is one to hide.
pub fn secret_name(name: &str) -> bool {
    if name.len() > 64 {
        return false;
    }
    let name = name.to_ascii_lowercase();
    // `PASSWORDS=list.txt`, `PASS_FILE=...`, `tokenizer`, `session_name`
    // are not secrets, but places and names.
    const NOT: &[&str] = &[
        "file",
        "path",
        "dir",
        "list",
        "tokeniz",
        "max_tokens",
        "name",
        "passwords",
        "field",
        "policy",
        "bypass",
        "compass",
        "passive",
    ];
    [
        "pass",
        "pwd",
        "secret",
        "token",
        "apikey",
        "api_key",
        "api-key",
        "session",
        "jwt",
        "access_key",
        "private_key",
        "credential",
    ]
    .iter()
    .any(|s| name.contains(s))
        && name != "pwd"
        && name != "oldpwd"
        && !NOT.iter().any(|n| name.contains(n))
}

/// The marks of a form, where they help: the passwords in it.
pub fn form(text: &str) -> Vec<Mark> {
    url::query(text)
}
