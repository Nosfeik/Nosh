//! Values that give themselves away, whatever the tool. Everything here is a
//! text without quotes in, and the ranges of it that are secret out.

use crate::target::Place;
use nosh_line::HOLE;
use std::ops::Range;

type Ranges = Vec<Range<usize>>;

/// Everything that can be told by its shape alone. `dice` is whether what is
/// long and looks random counts: it is the name of something for some tools.
pub fn all(text: &str, hashes: bool, dice: bool) -> Ranges {
    let mut found = Vec::new();
    if text.len() < 6 {
        return found;
    }
    urls(text, &mut found);
    found.extend(login(text, false));
    found.extend(header(text));
    named_values(text, &mut found);
    runs(text, dice, &mut found);
    private_key(text, &mut found);
    if hashes {
        found.extend(hash_with_name(text));
    }
    found
}

/// A value nobody would hide: nothing, what a variable says, what a tool puts
/// its own words in.
pub fn dull(text: &str) -> bool {
    let bare = text.trim();
    let literal = bare.chars().filter(|c| *c != HOLE).count();
    let brackets = [("<", ">"), ("{", "}"), ("[", "]"), ("%", "%")]
        .iter()
        .any(|(a, b)| bare.len() > 2 && bare.starts_with(a) && bare.ends_with(b));
    literal == 0
        || brackets
        // The keyword of a list: `ffuf -w passwords.txt:PASS`.
        || matches!(bare, "PASS" | "PASSWORD" | "TOKEN" | "HASH")
        || matches!(
            bare.to_ascii_lowercase().as_str(),
            "-" | "true" | "false" | "yes" | "no" | "on" | "off" | "null" | "none" | "nil"
        )
        || ["FUZZ", "FUZ2Z", "^PASS^", "^USER^", "§"]
            .iter()
            .any(|p| bare.contains(p))
}

/// The whole of a value, without what only is known when the line runs:
/// `prefix$REST` gives `prefix`.
pub fn literal(text: &str, from: usize) -> Ranges {
    if dull(text) {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut start = 0;
    for (at, c) in text.char_indices() {
        if c == HOLE {
            found.push(from + start..from + at);
            start = at + c.len_utf8();
        }
    }
    found.push(from + start..from + text.len());
    // A couple of letters beside a variable are not the secret.
    let whole = found.len() == 1;
    found.retain(|r| r.len() >= if whole { 1 } else { 4 });
    found
}

/// `scheme://user:password@host`
fn urls(text: &str, found: &mut Ranges) {
    let mut from = 0;
    while let Some(at) = text[from..].find("://") {
        let start = from + at + 3;
        let end = start
            + text[start..]
                .find(|c: char| c.is_whitespace() || matches!(c, '/' | '?' | '#' | '"' | '\''))
                .unwrap_or(text.len() - start);
        // A password can have a `/` when somebody forgot to encode it.
        let far = text[start..]
            .find(|c: char| c.is_whitespace() || matches!(c, '?' | '"' | '\''))
            .map_or(text.len(), |e| start + e);
        let end = if text[start..end].contains('@') || !text[start..far].contains('@') {
            end
        } else {
            start + text[start..far].rfind('@').unwrap_or(0) + 1
        };
        if let Some(sign) = text[start..end].rfind('@')
            && let Some(colon) = text[start..start + sign].find(':')
        {
            found.extend(literal(
                &text[start + colon + 1..start + sign],
                start + colon + 1,
            ));
        }
        from = start;
    }
}

/// `[domain/]user:password@host`, as impacket takes it. `sure` is when one is
/// expected here, and then any host will do.
pub fn login(text: &str, sure: bool) -> Ranges {
    if text.contains("://") {
        return Vec::new();
    }
    let Some(sign) = text.rfind('@') else {
        return Vec::new();
    };
    let (who, host) = (&text[..sign], &text[sign + 1..]);
    let Some(colon) = who.find(':') else {
        return Vec::new();
    };
    let user = &who[..colon];
    if user.is_empty() || user.contains(char::is_whitespace) || user == "mailto" {
        return Vec::new();
    }
    let host = host.split(['/', ':']).next().unwrap_or_default();
    let good = host.contains(HOLE)
        || host == "localhost"
        || match Place::parse(host) {
            Ok(Place::Name(name)) => sure || name.contains('.'),
            Ok(_) => true,
            Err(_) => sure,
        };
    if !good {
        return Vec::new();
    }
    literal(&who[colon + 1..], colon + 1)
}

/// `user:password` and `user%password`.
pub fn pair(text: &str) -> Ranges {
    match text.find([':', '%']) {
        Some(sign) => literal(&text[sign + 1..], sign + 1),
        None => Vec::new(),
    }
}

/// `Authorization: Bearer x`: only what comes after the name and the scheme.
pub fn header(text: &str) -> Ranges {
    let Some(sign) = text.find(':') else {
        return Vec::new();
    };
    let name = text[..sign].trim();
    let shaped = !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'));
    let known = matches!(
        name.to_ascii_lowercase().as_str(),
        "authorization" | "proxy-authorization" | "cookie" | "set-cookie"
    );
    if !shaped || !(known || (name.contains('-') && secret_name(name))) {
        return Vec::new();
    }
    let value = text[sign + 1..].trim_start();
    let mut from = text.len() - value.len();
    let mut value = value.trim_end();
    if let Some((scheme, rest)) = value.split_once(' ')
        && [
            "bearer",
            "basic",
            "token",
            "digest",
            "negotiate",
            "ntlm",
            "apikey",
            "jwt",
        ]
        .contains(&scheme.to_ascii_lowercase().as_str())
    {
        value = rest.trim_start();
        from = text[..from + scheme.len() + 1 + rest.len()].len() - value.len();
    }
    literal(value, from)
}

/// Whether what has this name is a secret: `DB_PASSWORD`, `apiKey`,
/// `aws_secret_access_key`, and not `TOKEN_URL` nor `bypass`.
pub fn secret_name(name: &str) -> bool {
    if matches!(name, "PWD" | "OLDPWD" | "pwd") {
        return false;
    }
    let parts = words(name);
    let Some(last) = parts.last() else {
        return false;
    };
    // It is about a secret, but it is not one.
    const ABOUT: &[&str] = &[
        "file", "path", "dir", "list", "url", "uri", "stdin", "policy", "length", "len", "count",
        "size", "expiry", "expires", "ttl", "type", "name", "field", "param", "prompt", "min",
        "max", "limit", "spray", "mode",
    ];
    if ABOUT.contains(&last.as_str()) {
        return false;
    }
    const ONE: &[&str] = &[
        "pass",
        "pwd",
        "pword",
        "pw",
        "jwt",
        "bearer",
        "cred",
        "creds",
        "credential",
        "credentials",
        "passcode",
        "phpsessid",
        "jsessionid",
    ];
    const ENDS: &[&str] = &[
        "password",
        "passwd",
        "passphrase",
        "token",
        "secret",
        "apikey",
        "sessionid",
    ];
    const BEFORE_KEY: &[&str] = &[
        "api",
        "access",
        "private",
        "secret",
        "auth",
        "encryption",
        "aes",
        "account",
        "shared",
    ];
    parts
        .iter()
        .any(|p| ONE.contains(&p.as_str()) || ENDS.iter().any(|e| p.ends_with(e)))
        || parts.windows(2).any(|two| {
            (two[1] == "key" && BEFORE_KEY.contains(&two[0].as_str()))
                || (two[0] == "session" && two[1] == "id")
        })
}

/// `dbPassword`, `DB_PASSWORD` and `SMBPass` in small words.
fn words(name: &str) -> Vec<String> {
    let letters: Vec<char> = name.chars().collect();
    let mut words = vec![String::new()];
    for (at, c) in letters.iter().enumerate() {
        if !c.is_alphanumeric() {
            words.push(String::new());
            continue;
        }
        let before = at.checked_sub(1).and_then(|i| letters.get(i));
        let after = letters.get(at + 1);
        let hump = c.is_uppercase()
            && (before.is_some_and(|b| b.is_lowercase())
                || (before.is_some_and(|b| b.is_uppercase())
                    && after.is_some_and(|a| a.is_lowercase())));
        if hump {
            words.push(String::new());
        }
        if let Some(word) = words.last_mut() {
            word.extend(c.to_lowercase());
        }
    }
    words.retain(|w| !w.is_empty());
    words
}

/// `password=x&...`, `"password": "x"`, `<password>x</password>`: in a form, a
/// JSON or an XML.
fn named_values(text: &str, found: &mut Ranges) {
    let letter = |b: u8| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-');
    let bytes = text.as_bytes();
    for (at, sign) in text.char_indices() {
        if !matches!(sign, '=' | ':' | '>') {
            continue;
        }
        // The name, to the left, maybe between quotes.
        let mut end = at;
        while end > 0 && matches!(bytes[end - 1], b'"' | b'\'' | b'\\' | b']') {
            end -= 1;
        }
        let quoted = end < at;
        let mut start = end;
        while start > 0 && letter(bytes[start - 1]) {
            start -= 1;
        }
        let before = start.checked_sub(1).map(|i| bytes[i]);
        let placed = match sign {
            '=' => true,
            ':' => quoted || before.is_none_or(|b| matches!(b, b'{' | b',' | b' ' | b'\n')),
            _ => matches!(before, Some(b'<' | b':')),
        };
        if !placed || !secret_name(&text[start..end]) {
            continue;
        }
        let rest = &text[at + 1..];
        let blank = rest.len() - rest.trim_start_matches(' ').len();
        let rest = &rest[blank..];
        // The quotes of a JSON inside another JSON come with a backslash.
        let open = ["\\\"", "\"", "'"]
            .into_iter()
            .find(|q| rest.starts_with(q));
        let from = at + 1 + blank + open.map_or(0, str::len);
        let rest = &text[from..];
        let length = match open {
            Some(quote) => rest.find(quote),
            None if sign == '>' => rest.find('<'),
            None => rest.find(|c: char| {
                c.is_whitespace() || matches!(c, '&' | ';' | ',' | '"' | '\'' | '}' | '<')
            }),
        };
        let value = &rest[..length.unwrap_or(rest.len())];
        if value.chars().count() >= 3 && !file_name(value) && !attack(value) {
            found.extend(literal(value, from));
        }
    }
}

/// What a pentester puts in a password field that is no password: it is
/// wanted in the report.
fn attack(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    [
        "' or ",
        "' and ",
        "'--",
        "' --",
        "1=1",
        "union select",
        "union all",
        "sleep(",
        "benchmark(",
        "<script",
        "{{",
        "${",
        "../",
        "$ne",
        "$gt",
        "waitfor",
        "' #",
        "'#",
    ]
    .iter()
    .any(|p| lower.contains(p))
}

/// How the tokens of the known services begin, and how long they are at least.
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
    ("xoxs-", 20),
    ("sk-", 24),
    ("sk_live_", 20),
    ("sk_test_", 20),
    ("rk_live_", 20),
    ("AKIA", 20),
    ("ASIA", 20),
    ("AIza", 35),
    ("ya29", 20),
    ("hf_", 30),
    ("npm_", 30),
    ("pypi-", 30),
    ("shpat_", 30),
    ("dop_v1_", 30),
    ("tskey-", 20),
    ("AGE-SECRET-KEY-", 40),
];

/// Tokens in any place of the text: those of known services, a JWT, and what
/// is long and looks thrown with dice.
fn runs(text: &str, dice: bool, found: &mut Ranges) {
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '+' | '=');
    let mut start = 0;
    while start < text.len() {
        let rest = &text[start..];
        let Some(skip) = rest.find(part) else { break };
        start += skip;
        let rest = &text[start..];
        let end = rest.find(|c| !part(c)).unwrap_or(rest.len());
        // `name=value`: the value.
        let run = &rest[..end];
        let bare = run.trim_end_matches('=');
        let from = bare.rfind('=').map_or(0, |i| i + 1);
        let run = &run[from..];
        if run.starts_with("eyJ") && !run.is_empty() {
            let long = token_with_dots(&rest[from..]);
            if long > run.len() || run.len() > 40 {
                found.push(start + from..start + from + long.max(run.len()));
                start += from + long.max(run.len());
                continue;
            }
        }
        let known = TOKENS
            .iter()
            .any(|(p, length)| run.starts_with(p) && run.len() >= *length);
        if known || (dice && random(run)) {
            found.push(start + from..start + from + run.len());
        }
        start += end;
    }
}

/// The length of `header.payload.signature`, or 0.
fn token_with_dots(text: &str) -> usize {
    let part = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '=');
    let whole = text.find(|c| !(part(c) || c == '.')).unwrap_or(text.len());
    let whole = text[..whole].trim_end_matches('.').len();
    let parts: Vec<&str> = text[..whole].split('.').collect();
    let good = parts.len() >= 2 && parts[0].len() >= 8 && parts[1].len() >= 4;
    if good { whole } else { 0 }
}

/// Long, with letters and numbers mixed as nobody would write them.
fn random(run: &str) -> bool {
    let bare = run.trim_end_matches('=');
    if bare.len() < 24 || bare.len() > 512 {
        return false;
    }
    let digits = bare.bytes().filter(u8::is_ascii_digit).count();
    let hex = bare.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    // A hash, a commit, a UUID: they say what something is, and open nothing.
    if digits < 2 || digits == bare.len() || hex {
        return false;
    }
    let kind = |b: u8| match b {
        b'0'..=b'9' => 1,
        b'a'..=b'z' => 2,
        b'A'..=b'Z' => 3,
        _ => 0,
    };
    let kinds: Vec<u8> = bare.bytes().map(kind).collect();
    let changes = kinds
        .windows(2)
        .filter(|w| w[0] != 0 && w[1] != 0 && w[0] != w[1])
        .count();
    let mixed = changes * 10 >= (kinds.len() - 1) * 3;
    mixed && !readable(run)
}

/// Base64 of a text is a payload, and is wanted as it is. Not when the
/// text is `user:password`.
fn readable(run: &str) -> bool {
    let Some(bytes) = base64(run) else {
        return false;
    };
    // PowerShell's `-enc` is UTF-16.
    let wide = bytes.len() > 4 && bytes.iter().skip(1).step_by(2).all(|b| *b == 0);
    let bytes: Vec<u8> = if wide {
        bytes.into_iter().step_by(2).collect()
    } else {
        bytes
    };
    let plain = |b: &&u8| b.is_ascii_graphic() || matches!(**b, b' ' | b'\n' | b'\t' | b'\r');
    let good = bytes.iter().filter(plain).count() * 20 >= bytes.len() * 19;
    let login = bytes.iter().filter(|b| **b == b':').count() == 1
        && !bytes.iter().any(u8::is_ascii_whitespace);
    good && !login
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut buffer, mut bits) = (0u32, 0);
    for b in text.trim_end_matches('=').bytes() {
        let value = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    Some(out)
}

fn private_key(text: &str, found: &mut Ranges) {
    if let Some(start) = text.find("-----BEGIN ")
        && text[start..].contains("PRIVATE KEY-----")
    {
        let end = text.rfind("-----").map_or(text.len(), |e| e + 5);
        found.push(start..end);
    }
}

fn hex(text: &str, length: usize) -> bool {
    text.len() == length && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The hashes that say what they are: `$krb5tgs$...`, `LM:NT`, a line of
/// `secretsdump`, NetNTLM.
pub fn hash_with_name(text: &str) -> Ranges {
    const NAMES: &[&str] = &[
        "$2a$",
        "$2b$",
        "$2y$",
        "$1$",
        "$5$",
        "$6$",
        "$7$",
        "$y$",
        "$apr1$",
        "$argon2",
        "$P$",
        "$H$",
        "$krb5tgs$",
        "$krb5asrep$",
        "$krb5pa$",
        "$DCC2$",
        "$NT$",
        "$8$",
        "$9$",
        "pbkdf2_sha256$",
        "{SSHA}",
    ];
    // `root:$6$...:19000:0:` too.
    for name in NAMES {
        if let Some(at) = text.find(name)
            && text.len() - at > name.len() + 8
            && (at == 0 || text.as_bytes()[at - 1] == b':')
        {
            let end = text[at..]
                .find(char::is_whitespace)
                .map_or(text.len(), |e| at + e);
            return std::iter::once(at..end).collect();
        }
    }
    let fields: Vec<&str> = text.split(':').collect();
    let start = |n: usize| fields[..n].iter().map(|f| f.len() + 1).sum::<usize>();
    let is = |n: usize, length: usize| fields.get(n).is_some_and(|f| hex(f, length));
    match fields.len() {
        2 if (is(0, 32) || fields[0].is_empty()) && is(1, 32) => literal(text, 0),
        // user:rid:LM:NT:::
        4.. if is(2, 32) && is(3, 32) => literal(&text[start(2)..start(4) - 1], start(2)),
        // user::domain:challenge:proof:blob
        6 if fields[1].is_empty() && fields[3].len() >= 16 && fields[4].len() >= 32 => {
            literal(&text[start(3)..], start(3))
        }
        _ => Vec::new(),
    }
}

/// Any hash, also the ones that are only hexadecimal: where one is expected.
pub fn hash(text: &str) -> Ranges {
    if [32, 40, 56, 64, 96, 128].iter().any(|l| hex(text, *l)) {
        return literal(text, 0);
    }
    hash_with_name(text)
}

/// `hash:plain`, a line of a pot file: the plain text.
pub fn cracked(text: &str) -> Ranges {
    match text.split_once(':') {
        Some((left, plain))
            if [32, 40, 64, 128].iter().any(|l| hex(left, *l))
                && !plain.is_empty()
                && ![32, 40, 64, 128].iter().any(|l| hex(plain, *l)) =>
        {
            literal(plain, left.len() + 1)
        }
        _ => Vec::new(),
    }
}

/// The name of a file, there or not: `~/lists/top`, `passwords.txt`.
pub fn file_name(text: &str) -> bool {
    let start = ["/", "./", "../", "~/"].iter().any(|p| text.starts_with(p));
    start || list_name(text)
}

/// The same, only by how it ends: a password can start with a `/`.
pub fn list_name(text: &str) -> bool {
    [
        ".txt", ".lst", ".list", ".dict", ".dic", ".csv", ".json", ".xml", ".pem", ".key", ".pfx",
        ".pub", ".conf", ".ini", ".yml", ".yaml", ".jar", ".cookies",
    ]
    .iter()
    .any(|e| text.ends_with(e))
}
