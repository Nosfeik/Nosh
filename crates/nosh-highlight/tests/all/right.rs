//! Lines that are right, in a machine that has everything they name: nothing
//! in them may look wrong, neither when they are done nor at any moment while
//! they are typed.

use crate::{Fake, aliases};
use nosh_config::{KINDS, Style};
use nosh_highlight::{Named, PathKind, VarState, World, paint};
use nosh_line::Options;
use nosh_spec::Specs;
use std::net::IpAddr;

struct Everything;

/// What the lines write: it is not there yet.
fn is_output(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.starts_with("out") || name.starts_with("new.") || path == "scan/red"
}

impl World for Everything {
    fn named(&self, command: &str) -> Named {
        if matches!(command, "f" | "bar" | "secretsdump.py" | "./bar") {
            return Named::Nothing;
        }
        Named::Program
    }

    fn is_program(&self, command: &str) -> bool {
        self.named(command) == Named::Program
    }

    fn alias(&self, _: &str) -> Option<&str> {
        None
    }

    fn is_global_alias(&self, _: &str) -> bool {
        false
    }

    fn path(&self, path: &str) -> PathKind {
        if is_output(path) {
            PathKind::New
        } else if path.contains('.') && !path.ends_with(['.', '/']) {
            PathKind::File
        } else {
            PathKind::Dir
        }
    }

    fn var(&self, name: &str) -> VarState {
        match name {
            "TARGET" => VarState::Set(Some("10.10.10.5".to_owned())),
            "NOPE" | "host" | "port" | "h" | "i" | "y" | "arr" => VarState::Unset,
            _ => VarState::Set(None),
        }
    }

    fn has_cdpath(&self) -> bool {
        false
    }

    fn is_mine(&self, address: IpAddr) -> bool {
        Fake.is_mine(address)
    }

    fn is_interface(&self, name: &str) -> bool {
        name == "tun0"
    }

    fn in_scope(&self, _: &str) -> Option<bool> {
        None
    }
}

fn is_error(kind: &str) -> bool {
    let mut name = kind;
    loop {
        if let Some(info) = KINDS.iter().find(|k| k.name == name) {
            return info.style.contains("error");
        }
        match name.rfind('.') {
            Some(dot) => name = &name[..dot],
            None => return false,
        }
    }
}

/// The pieces of a line that look wrong.
fn wrong(line: &str, cursor: usize) -> Vec<String> {
    let script = nosh_line::parse_with(line, Options::default(), &aliases());
    paint(line, cursor, &script, &Everything, &Specs)
        .regions
        .iter()
        .filter(|r| is_error(r.kind))
        .map(|r| format!("{}({})", r.kind, r.span.of(line)))
        .collect()
}

const LINES: &str = include_str!("right.txt");

#[test]
fn a_right_line_has_nothing_wrong() {
    let bad: Vec<String> = LINES
        .lines()
        .filter_map(|line| {
            let wrong = wrong(line, usize::MAX);
            (!wrong.is_empty()).then(|| format!("{line}\n    {}", wrong.join(" ")))
        })
        .collect();
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

/// Every prefix, with the cursor at its end. Only the quote that is still open
/// may be marked, as the design has it, and it stays so until it is closed.
#[test]
fn nothing_blinks_while_it_is_typed() {
    let mut bad = Vec::new();
    for line in LINES.lines() {
        for (at, letter) in line.char_indices() {
            let typed = &line[..at + letter.len_utf8()];
            let wrong: Vec<String> = wrong(typed, typed.len())
                .into_iter()
                .filter(|w| !w.starts_with("string.unclosed"))
                .collect();
            if !wrong.is_empty() {
                bad.push(format!("{typed}\n    {}", wrong.join(" ")));
                break;
            }
        }
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

/// The templates that nosh itself offers, with their holes filled.
#[test]
fn the_templates_have_nothing_wrong() {
    let mut bad = Vec::new();
    for template in nosh_spec::templates() {
        let mut line = String::new();
        for piece in template.pieces() {
            match piece {
                nosh_spec::TemplatePiece::Text(text) => line.push_str(&text),
                nosh_spec::TemplatePiece::Hole(hole) => line.push_str(sample(&hole)),
            }
        }
        let wrong = wrong(&line, usize::MAX);
        if !wrong.is_empty() {
            bad.push(format!("{}: {line}\n    {}", template.id, wrong.join(" ")));
        }
    }
    assert!(bad.is_empty(), "{}\n{}", bad.len(), bad.join("\n"));
}

fn sample(hole: &nosh_spec::Hole) -> &'static str {
    if !hole.default.is_empty() {
        return hole.default;
    }
    match hole.kind.name() {
        "target" | "host" | "ip" | "dc" | "resolver" => "10.10.10.5",
        "cidr" => "10.10.10.0/24",
        "hostport" => "10.10.10.5:80",
        "domain" => "corp.local",
        "url" => "http://t.htb",
        "proxy" => "http://127.0.0.1:8080",
        "lhost" => "10.10.14.7",
        "port" | "ports" | "lport" => "8080",
        "interface" => "tun0",
        "nthash" => "31d6cfe0d16ae931b73c59d7e0c089c0",
        "int" | "duration" | "size" | "id" => "5",
        "user" => "bob",
        "password" => "'P@ss w0rd'",
        "outfile" => "out.txt",
        "outdir" => "out",
        "dir" => "loot",
        "package" => "com.example.app",
        "mac" => "aa:bb:cc:dd:ee:ff",
        "email" => "bob@corp.local",
        "header" => "'X-A: b'",
        _ => "x.txt",
    }
}

#[test]
fn an_underline_warns_and_nothing_else_does() {
    let palette = nosh_config::Palette::new(
        nosh_config::Mode::Dark,
        nosh_config::Accent::Nosbar,
        nosh_config::Mine::Auto,
        nosh_config::ErrorHue::Auto,
    );
    for kind in KINDS {
        let style = Style::parse(kind.style, &palette).unwrap();
        assert!(
            style.underline || !is_error(kind.name),
            "{}: the color alone is not enough",
            kind.name
        );
    }
}
