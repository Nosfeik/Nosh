//! Ports: lists of them, and what is forwarded from where to where.

use super::{Mark, Subject, add, target};
use crate::regions::Kind;
use nosh_line::HOLE;
use nosh_spec::ValueKind;

pub fn classify(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    if subject.hint != ValueKind::Ports {
        return None;
    }
    let text = subject.text;
    // `docker -p 127.0.0.1:8080:80`, and names that are no port at all.
    if let Some(marks) = forward(subject) {
        return Some(marks);
    }
    let mut marks = list(text)?;
    // `ssh -D` opens it here.
    if subject.kind == "lport" || (subject.tool == "ssh" && subject.option == Some("-D")) {
        for mark in &mut marks {
            mark.kind = "port.mine";
        }
    }
    Some(marks)
}

/// `80`, `22,80,8000-8100`, `T:80,U:53`, `-`, `http*`. `None` for what cannot
/// be a list of ports.
pub fn list(text: &str) -> Option<Vec<Mark>> {
    // `-p-`: all of them.
    if text == "-" {
        return Some(vec![Mark::new(0, 1, "port")]);
    }
    if text.contains(char::is_whitespace) {
        return None;
    }
    let mut marks = Vec::new();
    let mut at = 0;
    for piece in text.split_inclusive([',', '-', ':']) {
        let port = piece.trim_end_matches([',', '-', ':']);
        // `T:80,U:53`
        let protocol = piece.ends_with(':') && port.len() == 1;
        if !port.is_empty() && !protocol {
            marks.push(Mark::new(at, at + port.len(), kind(port)));
        }
        if port.len() < piece.len() || protocol {
            let from = if protocol { at } else { at + port.len() };
            marks.push(Mark::new(from, at + piece.len(), "port.sign"));
        }
        at += piece.len();
    }
    Some(marks)
}

/// A port, or something that cannot be one. Names (`http`) are fine.
pub fn kind(port: &str) -> Kind {
    let number = port.bytes().all(|b| b.is_ascii_digit());
    if number && port.parse::<u16>().is_err() {
        "port.bad"
    } else {
        "port"
    }
}

/// `8080:127.0.0.1:80` of `ssh -L`, `R:1080:socks` of chisel, `8080:80` of
/// docker, `tcp:27042` of `adb forward`.
pub fn forward(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    if !text.contains(':')
        || text.contains(['/', '@', '[']) && !text.ends_with("/tcp") && !text.ends_with("/udp")
    {
        return None;
    }
    let fields: Vec<&str> = text.split(':').collect();
    let port = |f: &str| {
        let f = f.trim_end_matches("/tcp").trim_end_matches("/udp");
        (!f.is_empty() && f.len() <= 5 && f.bytes().all(|b| b.is_ascii_digit())) || is_hole(f)
    };
    let host = |f: &str| target::ip(f).is_some() || target::name(f, true) || f == "*";
    let good = match fields.as_slice() {
        // An `ssh -D` or a `docker -p`: two numbers alone may be a time.
        [a, b] => {
            (port(a) && port(b) && subject.hint == ValueKind::Ports)
                || (matches!(*a, "tcp" | "udp") && port(b))
        }
        [a, b, c] => {
            (port(a) && host(b) && port(c) && !port(b))
                || (host(a) && !port(a) && port(b) && port(c))
                || (*a == "R" && port(b) && *c == "socks")
        }
        [a, b, c, d] => {
            (port(b) && host(c) && port(d) && (host(a) || a.is_empty()))
                || (*a == "R" && port(b) && host(c) && port(d))
        }
        [a, b, c, d, e] => *a == "R" && host(b) && port(c) && host(d) && port(e),
        _ => false,
    };
    if !good {
        return None;
    }
    let mut marks = Vec::new();
    let mut at = 0;
    for (number, field) in fields.iter().enumerate() {
        if number > 0 {
            // The `R:` of chisel is no port.
            let named = fields[number - 1] == "R";
            let from = if named { 0 } else { at - 1 };
            marks.push(Mark::new(
                from,
                at,
                if named { "url.sign" } else { "port.sign" },
            ));
        }
        if port(field) {
            marks.push(Mark::new(
                at,
                at + field.len(),
                kind(field.split('/').next()?),
            ));
        } else if !matches!(*field, "R" | "socks" | "tcp" | "udp" | "*" | "") {
            let known =
                target::ip(field).unwrap_or_else(|| vec![Mark::new(0, field.len(), "domain")]);
            add(&mut marks, at, known);
        }
        at += field.len() + 1;
    }
    // `ssh -L 8080:127.0.0.1:80`: the first port opens here, and the rest is
    // as the other side sees it. With `-R` it is the other way around.
    if subject.option == Some("-L") {
        for mark in marks.iter_mut().take_while(|m| m.kind.starts_with("port")) {
            mark.kind = "port.mine";
        }
    } else {
        target::mine(subject, text, &mut marks);
    }
    Some(marks)
}

fn is_hole(text: &str) -> bool {
    text.chars().eq([HOLE])
}
