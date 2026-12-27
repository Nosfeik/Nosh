//! Tools that write their values in a way of their own.

use super::{Mark, Subject, add, classify as again};
use nosh_spec::ValueKind;

pub fn classify(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    match subject.tool {
        "dig" | "drill" | "dog" => server(subject),
        "socat" => socat(subject),
        tool if tool.contains("freerdp") => slash(subject),
        _ => name_of_ldap(subject),
    }
}

/// `@10.10.10.5`: the server that is asked.
fn server(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let host = subject.text.strip_prefix('@')?;
    let mut marks = vec![Mark::new(0, 1, "url.sign")];
    add(&mut marks, 1, again(&subject.with(host, ValueKind::Host)));
    Some(marks)
}

/// `TCP-LISTEN:4444,fork`, `TCP:10.10.10.5:80`, `EXEC:/bin/bash,pty`
fn socat(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    let (kind, rest) = text.split_once(':')?;
    let good = !kind.is_empty() && kind.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    if !good {
        return None;
    }
    let at = kind.len() + 1;
    let address = rest.split(',').next().unwrap_or(rest);
    let mut marks = vec![Mark::new(0, at, "url.scheme")];
    let upper = kind.to_ascii_uppercase();
    let hint = if upper.ends_with("LISTEN") || upper.ends_with("-L") {
        ValueKind::Ports
    } else if ["TCP", "UDP", "SCTP", "OPENSSL", "SSL", "SOCKS", "PROXY"]
        .iter()
        .any(|p| upper.starts_with(p))
    {
        ValueKind::Host
    } else {
        ValueKind::Any
    };
    add(&mut marks, at, again(&subject.with(address, hint)));
    if address.len() < rest.len() {
        marks.push(Mark::new(at + address.len(), text.len(), "option"));
    }
    Some(marks)
}

/// `/v:10.10.10.5`, `/u:admin`, `/p:secret`, `+clipboard`
fn slash(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    let name = text.strip_prefix('/')?;
    let (name, value) = name.split_once(':').unwrap_or((name, ""));
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
    {
        return None;
    }
    let mut marks = vec![Mark::new(0, 1 + name.len(), "option")];
    if value.is_empty() {
        return Some(marks);
    }
    let sign = 1 + name.len();
    marks.push(Mark::new(sign, sign + 1, "assign.sign"));
    let hint = match name {
        "v" | "g" | "d" => ValueKind::Host,
        "u" | "gu" => ValueKind::User,
        "p" | "gp" => ValueKind::Password,
        "pth" => ValueKind::Hash,
        "port" => ValueKind::Ports,
        _ => ValueKind::Text,
    };
    add(&mut marks, sign + 1, again(&subject.with(value, hint)));
    Some(marks)
}

/// `cn=admin,dc=corp,dc=local`, as LDAP names things.
fn name_of_ldap(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    const PARTS: &[&str] = &["c", "cn", "dc", "l", "o", "ou", "uid"];
    let text = subject.text;
    let pieces = text.split(',').map(|piece| piece.split_once('='));
    let all = text.contains(',')
        && pieces.clone().all(|pair| {
            pair.is_some_and(|(name, _)| {
                PARTS.contains(&name.trim_start().to_ascii_lowercase().as_str())
            })
        });
    if !all {
        return None;
    }
    let mut marks = Vec::new();
    let mut at = 0;
    for (name, value) in pieces.flatten() {
        if at > 0 {
            marks.push(Mark::new(at - 1, at, "url.sign"));
        }
        let sign = at + name.len();
        marks.push(Mark::new(at, sign, "key"));
        marks.push(Mark::new(sign, sign + 1, "assign.sign"));
        let kind = match name.trim_start().to_ascii_lowercase().as_str() {
            "dc" => "domain",
            "uid" => "user",
            _ => "url.value",
        };
        if !value.is_empty() {
            marks.push(Mark::new(sign + 1, sign + 1 + value.len(), kind));
        }
        at = sign + value.len() + 2;
    }
    Some(marks)
}
