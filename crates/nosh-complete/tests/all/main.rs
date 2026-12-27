//! A spec and a cursor in, the candidates out.

#![allow(clippy::unwrap_used, clippy::panic)]

mod templates;
mod words;

use nosh_complete::{Answer, Host, Item, Request, Suffix, What, World, offer};
use nosh_spec::Lang;
use std::net::IpAddr;
use std::path::{Path, PathBuf};

/// A machine with a tunnel, two hosts it knows and a few wordlists.
pub struct Lab;

impl World for Lab {
    fn home(&self) -> PathBuf {
        PathBuf::from("/home/x")
    }

    fn interfaces(&self) -> Vec<(String, IpAddr)> {
        [
            ("lo", "127.0.0.1"),
            ("eth0", "192.168.1.20"),
            ("tun0", "10.10.14.2"),
            ("tun0", "dead:beef::2"),
        ]
        .map(|(n, a)| (n.to_owned(), a.parse().unwrap()))
        .into()
    }

    fn size(&self, path: &Path) -> Option<u64> {
        const FILES: &[(&str, u64)] = &[
            ("Discovery/Web-Content/raft-medium-directories.txt", 250_132),
            ("Discovery/Web-Content/common.txt", 38_467),
        ];
        if path == Path::new("/usr/share/wordlists/rockyou.txt") {
            return Some(139_921_507);
        }
        let inside = path.strip_prefix("/home/x/SecLists").ok()?;
        FILES
            .iter()
            .find(|(name, _)| Path::new(name) == inside)
            .map(|(_, size)| *size)
    }

    fn is_dir(&self, path: &Path) -> bool {
        [
            Path::new("/home/x/SecLists"),
            Path::new("/usr/share/wordlists"),
        ]
        .contains(&path)
    }

    fn first_line(&self, path: &Path) -> Option<String> {
        (path == Path::new("tgs.txt")).then(|| "$krb5tgs$23$*svc$CORP$x*$a$b".to_owned())
    }

    fn hosts(&self) -> Vec<Host> {
        vec![
            Host::new("10.10.10.5", "dc01.corp.local dc01"),
            Host::new("dc01.corp.local", "10.10.10.5"),
            Host::new("dc01", "10.10.10.5"),
        ]
    }

    fn resolvers(&self) -> Vec<Host> {
        vec![Host::new("10.10.10.5", "/etc/resolv.conf")]
    }
}

/// The request for a line whose cursor is at `|`, with nothing quoted in it
/// but what is said by `quote`.
pub fn request(line: &str) -> Request {
    let (before, after) = line.split_once('|').unwrap();
    let mut before: Vec<String> = before.split(' ').map(str::to_owned).collect();
    let mut typed = before.pop().unwrap();
    let quote = typed.chars().next().filter(|c| matches!(c, '"' | '\''));
    if quote.is_some() {
        typed.remove(0);
    }
    Request {
        lang: Lang::Es,
        quote,
        typed,
        before,
        after: after.split_whitespace().map(str::to_owned).collect(),
        ..Request::default()
    }
}

pub fn answer(line: &str) -> Answer {
    offer(&request(line), &Lab)
}

/// The same with variables: `NAME=value`, or a secret one with only its name.
pub fn answer_with(vars: &[&str], line: &str) -> Answer {
    let mut request = request(line);
    for var in vars {
        let (name, value) = match var.split_once('=') {
            Some((name, value)) => (name, Some(value.to_owned())),
            None => (*var, None),
        };
        request.vars.insert(name.to_owned(), value);
    }
    offer(&request, &Lab)
}

pub fn items(answer: &Answer) -> Vec<&Item> {
    answer
        .groups
        .iter()
        .filter_map(|g| match &g.what {
            What::Matches(sets) => Some(sets),
            _ => None,
        })
        .flatten()
        .flat_map(|s| &s.items)
        .collect()
}

pub fn values(answer: &Answer) -> Vec<&str> {
    items(answer).iter().map(|i| i.value.as_str()).collect()
}

pub fn suffix(answer: &Answer) -> Suffix {
    match &answer.groups[0].what {
        What::Matches(sets) => sets[0].suffix,
        other => panic!("{other:?}"),
    }
}

pub fn loose(answer: &Answer) -> bool {
    match &answer.groups[0].what {
        What::Matches(sets) => sets[0].loose,
        other => panic!("{other:?}"),
    }
}
