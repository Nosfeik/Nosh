//! `NAME=value` among the arguments: `LHOST=10.10.14.3` of msfvenom,
//! `if=/dev/sda` of dd, `-e DISPLAY=:0` of docker.

use super::{Mark, Subject, add, classify as again, credentials};
use nosh_spec::ValueKind;

pub fn classify(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    let sign = text.find('=')?;
    let (name, value) = (&text[..sign], &text[sign + 1..]);
    let plain = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_-.:[]".contains(&b));
    // `a==`, `x=1&y=2` and prose are something else.
    if !plain || value.starts_with('=') || value.contains(['&', '\n']) {
        return None;
    }
    if text.contains(' ') && !matches!(subject.hint, ValueKind::Any | ValueKind::Text) {
        return None;
    }
    // The end of a base64, not a name without its value.
    if value.is_empty() && super::shape::is_base64(text) {
        return None;
    }
    let mut marks = vec![
        Mark::new(0, sign, "key"),
        Mark::new(sign, sign + 1, "assign.sign"),
    ];
    if value.is_empty() {
        return Some(marks);
    }
    let (hint, kind) = hint(name);
    let inner = Subject {
        kind,
        ..subject.with(value, hint)
    };
    add(&mut marks, sign + 1, again(&inner));
    Some(marks)
}

/// What a variable of that name holds, and the kind of the specs it is.
pub fn hint(name: &str) -> (ValueKind, &'static str) {
    match name.to_ascii_uppercase().as_str() {
        "LHOST" | "SRVHOST" | "REVERSELISTENERBINDADDRESS" => (ValueKind::Host, "lhost"),
        "LPORT" | "SRVPORT" => (ValueKind::Ports, "lport"),
        "TARGET" | "RHOST" | "RHOSTS" | "DC" | "DC_IP" | "DOMAIN" | "VHOST" => {
            (ValueKind::Host, "")
        }
        "RPORT" | "PORT" => (ValueKind::Ports, ""),
        "URL" | "TARGETURL" | "HTTP_PROXY" | "HTTPS_PROXY" | "ALL_PROXY" => (ValueKind::Url, ""),
        _ if credentials::secret_name(name) => (ValueKind::Password, ""),
        _ => (ValueKind::Any, ""),
    }
}
