//! `nosh complete 'LINE'` and `nosh tpl WORDS`, for who has no zsh at hand.

use crate::answer::What;
use crate::offer;
use crate::request::Request;
use crate::world::Machine;
use nosh_core::{Session, Shell};
use nosh_spec::{Lang, Template, search};
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;

/// Whoever reads may leave before the end (`| head`): that is no failure.
fn say(lines: &[String]) {
    for line in lines {
        if writeln!(std::io::stdout(), "{line}").is_err() {
            return;
        }
    }
}

/// `nosh complete 'nmap -p '`: what can go at the end of a line.
pub fn cli(args: &[String]) -> ExitCode {
    let [line] = args else {
        eprintln!("nosh complete LINE");
        return ExitCode::from(2);
    };
    let script = nosh_line::parse(line, nosh_line::Options::default());
    let at = nosh_line::cursor::at(&script, line, line.len());
    let Some(command) = at.command else {
        return ExitCode::FAILURE;
    };
    let words = command.name.iter().chain(&command.args);
    let words = words
        .filter_map(|i| at.script.items.get(*i))
        .filter(|i| i.span.end < at.span.start.max(1))
        .map(|i| i.span.of(line).to_owned());
    let session = Session::offline(Shell {
        home: std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_default(),
        ..Shell::default()
    });
    let request = Request {
        lang: Lang::chosen(),
        before: words.collect(),
        typed: at.span.of(line).to_owned(),
        ..Request::default()
    };
    let answer = offer(&request, &Machine(&session));
    let mut lines = Vec::new();
    for group in &answer.groups {
        lines.push(format!("[{}] {}", group.tag, group.title));
        let What::Matches(sets) = &group.what else {
            lines.push(format!("  {:?}", group.what));
            continue;
        };
        for item in sets.iter().flat_map(|s| &s.items) {
            lines.push(format!("  {}\t{}", item.value, item.note));
        }
    }
    say(&lines);
    ExitCode::from(u8::from(answer.groups.is_empty()))
}

/// `nosh tpl WORDS`: the templates that have them.
pub fn templates_cli(args: &[String]) -> ExitCode {
    let found = search(&args.join(" "));
    let lang = Lang::chosen();
    let width = found.iter().map(|t| t.id.len()).max().unwrap_or(0);
    let line = |t: &&Template| format!("{:width$}  {}", t.id, t.text.get(lang));
    say(&found.iter().map(line).collect::<Vec<_>>());
    ExitCode::from(u8::from(found.is_empty()))
}
