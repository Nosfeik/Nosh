//! What is asked of a whole line: what it hides, which tools it runs, and
//! whether it is one of nosh's own.

use crate::redact::{self, Rules, Secret};
use nosh_config::section::{Engage, Secrets};
use nosh_core::Shell;
use nosh_core::disk::{Disk, Kind};
use nosh_line::Options;

/// The secrets of a line typed in this shell, as the settings want. `known`
/// are the ones it had before.
pub fn secrets(
    line: &str,
    known: &[String],
    shell: &Shell,
    disk: &Disk,
    settings: &Engage,
) -> Vec<Secret> {
    let file = |name: &str| {
        let path = match name.strip_prefix("~/") {
            Some(rest) => shell.home.join(rest),
            None => shell.cwd.join(name),
        };
        matches!(disk.kind(&path), Kind::File | Kind::Dir)
    };
    let rules = Rules {
        hashes: settings.hashes,
        // The history is already in its place when a line is run.
        options: Options {
            comments: shell.options.contains("interactivecomments"),
            history: false,
        },
        file: &file,
        aliases: &shell.aliases,
        known,
    };
    redact::find(line, &rules)
}

/// The line as it goes to the log. The shell sends it already marked when it
/// goes through the history; this is for when it does not.
pub fn for_log(line: &str, shell: &Shell, disk: &Disk, settings: &Engage) -> String {
    if settings.secrets == Secrets::Keep {
        return line.to_owned();
    }
    let secrets = secrets(line, &[], shell, disk, settings);
    // Without a number: this one is no variable of any shell.
    redact::mark(line, &secrets, |_| "NOSH_SECRET".to_owned())
}

/// The command of a line that asks for its output to be kept: that one, and
/// not `nosh`, is what was run.
pub fn without_keep(line: &str) -> &str {
    let mut rest = line.trim_start();
    for words in [&["nosh", "log", "keep"][..], &["keep"][..]] {
        let mut at = rest;
        let all = words.iter().all(|word| {
            let next = at
                .strip_prefix(word)
                .filter(|r| r.starts_with(char::is_whitespace));
            at = next.map_or(at, str::trim_start);
            next.is_some()
        });
        if all {
            rest = at.strip_prefix("-- ").unwrap_or(at);
            break;
        }
    }
    rest
}

/// The names of what a line runs, without folders: `sudo`, `nmap`, `tee`.
pub fn tools(line: &str) -> Vec<String> {
    let script = nosh_line::parse(line, Options::default());
    let name = |item: usize| {
        let word = script.items.get(item).and_then(|i| i.word())?;
        let text = word.cook(line).text;
        Some(text.rsplit('/').next().unwrap_or_default().to_owned())
    };
    script
        .commands
        .iter()
        .flat_map(|c| c.prefixes.iter().map(|p| p.word).chain(c.name))
        .filter_map(name)
        .collect()
}

/// Whether a line only talks to nosh: it says nothing in a report.
pub fn own(line: &str) -> bool {
    let tools = tools(line);
    !tools.is_empty()
        && tools
            .iter()
            .all(|t| matches!(t.as_str(), "nosh" | "target" | "eng" | "note"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_behind_keep() {
        assert_eq!(without_keep("nosh log keep nmap -p80 x"), "nmap -p80 x");
        assert_eq!(without_keep("nosh  log keep -- ls -la"), "ls -la");
        assert_eq!(without_keep("keep ls"), "ls");
        assert_eq!(without_keep("keepass x"), "keepass x");
        assert_eq!(without_keep("nosh log"), "nosh log");
        assert_eq!(without_keep("nosh log keep"), "nosh log keep");
    }

    #[test]
    fn what_runs() {
        assert_eq!(
            tools("sudo /usr/bin/nmap x | tee a && FOO=1 curl y"),
            ["sudo", "nmap", "tee", "curl"]
        );
        assert!(own("nosh log") && own("target set x") && own("eng use a; target list"));
        assert!(!own("nmap x; target set y") && !own("A=1") && !own(""));
    }

    #[test]
    fn a_line_for_the_log() {
        let shell = Shell::default();
        let disk = Disk::default();
        let mut settings = Engage::default();
        let line = "nxc smb a -u x -p Clave1; nxc smb b -u x -p Clave1 -H Clave2";
        let marked = for_log(line, &shell, &disk, &settings);
        assert_eq!(
            marked,
            "nxc smb a -u x -p $NOSH_SECRET; nxc smb b -u x -p $NOSH_SECRET -H $NOSH_SECRET"
        );
        // It comes marked from the history: nothing more is found in it.
        assert_eq!(for_log(&marked, &shell, &disk, &settings), marked);
        settings.secrets = Secrets::Keep;
        assert_eq!(for_log(line, &shell, &disk, &settings), line);
    }
}
