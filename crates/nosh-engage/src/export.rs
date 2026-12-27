//! The log as Markdown, for the report: a table with everything in its order,
//! and a section for each command that is evidence.

use crate::folder::Engagement;
use crate::log::{self, Entry, Note};
use crate::say::say;
use crate::time::{Stamp, took};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::PathBuf;

/// What is told of an engagement.
pub struct Report {
    pub name: String,
    pub engagement: Engagement,
    pub folder: PathBuf,
    pub entries: Vec<Entry>,
    pub notes: Vec<Note>,
    pub evidence: BTreeMap<u64, String>,
}

pub enum Row<'a> {
    Command(&'a Entry),
    Note(&'a Note),
}

impl Row<'_> {
    pub fn when(&self) -> Stamp {
        match self {
            Self::Command(entry) => entry.started,
            Self::Note(note) => note.when,
        }
    }
}

impl Report {
    /// The commands and the notes, as they happened.
    pub fn rows(&self) -> Vec<Row<'_>> {
        let mut rows: Vec<Row<'_>> = self.entries.iter().map(Row::Command).collect();
        rows.extend(self.notes.iter().map(Row::Note));
        rows.sort_by_key(Row::when);
        rows
    }
}

pub fn markdown(report: &Report) -> String {
    let mut out = format!("# {}\n", report.name);
    let rows = report.rows();
    if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
        let (from, to) = (first.when(), last.when());
        let _ = if from.date() == to.date() {
            write!(out, "\n{} ({})\n", from.date(), from.zone())
        } else {
            write!(out, "\n{} – {} ({})\n", from.date(), to.date(), from.zone())
        };
    }
    for (title, lines) in [
        ("Targets", &report.engagement.targets),
        (say("Alcance", "Scope"), &report.engagement.scope),
    ] {
        if !lines.is_empty() {
            let _ = write!(out, "\n## {title}\n\n");
            for line in lines {
                let _ = match line.strip_prefix('!') {
                    Some(line) => writeln!(out, "- {} ({})", code(line), say("fuera", "out")),
                    None if line.contains(' ') => writeln!(out, "- {}", escape(line)),
                    None => writeln!(out, "- {}", code(line)),
                };
            }
        }
    }
    if !rows.is_empty() {
        table(&mut out, &rows);
    }
    sections(&mut out, report);
    out
}

fn table(out: &mut String, rows: &[Row<'_>]) {
    let _ = write!(
        out,
        "\n## {}\n\n| # | {} | {} | Target | {} | {} |\n|--:|---|---|---|--:|--:|\n",
        say("Bitácora", "Log"),
        say("Inicio", "Start"),
        say("Orden", "Command"),
        say("Duración", "Took"),
        say("Código", "Exit code"),
    );
    // The day only where it changes.
    let mut day = String::new();
    for row in rows {
        let when = row.when();
        let mut clock = when.clock();
        if when.date() != day {
            day = when.date();
            clock = format!("{day} {clock}");
        }
        let _ = match row {
            Row::Command(entry) => writeln!(
                out,
                "| {} | {clock} | {} | {} | {} | {} |",
                entry.id,
                code(&entry.command).replace('|', "\\|"),
                escape(&entry.target).replace('|', "\\|"),
                entry.took.map(took).unwrap_or_default(),
                entry.status.map(|s| s.to_string()).unwrap_or_default(),
            ),
            Row::Note(note) => writeln!(
                out,
                "| | {clock} | {} | {} | | |",
                escape(&note.text).replace('|', "\\|").replace('\n', "<br>"),
                escape(&note.target).replace('|', "\\|"),
            ),
        };
    }
}

fn sections(out: &mut String, report: &Report) {
    let marked = |e: &&Entry| report.evidence.contains_key(&e.id);
    let mut marked = report.entries.iter().filter(marked).peekable();
    if marked.peek().is_none() {
        return;
    }
    let _ = write!(out, "\n## {}\n", say("Evidencia", "Evidence"));
    for entry in marked {
        let note = report.evidence.get(&entry.id).map(String::as_str);
        let title = note.filter(|n| !n.trim().is_empty());
        let title = title.map_or_else(
            || crate::line::tools(&entry.command).join(", "),
            |n| n.lines().next().unwrap_or_default().to_owned(),
        );
        let _ = write!(out, "\n### {}. {}\n\n", entry.id, escape(&title));
        for line in note.unwrap_or_default().lines().skip(1) {
            let _ = writeln!(out, "{}", escape(line));
        }
        let mut facts = vec![format!(
            "{} {} ({})",
            entry.started.date(),
            entry.started.clock(),
            entry.started.zone()
        )];
        facts.extend(entry.took.map(took));
        facts.extend(
            entry
                .status
                .map(|s| format!("{} {s}", say("código", "exit code"))),
        );
        if !entry.target.is_empty() {
            facts.push(code(&entry.target));
        }
        facts.push(code(&entry.dir.to_string_lossy()));
        let _ = write!(out, "{}\n\n", facts.join(" · "));
        block(out, "sh", &entry.command);
        if let Some(output) = log::output(&report.folder, entry.id) {
            out.push('\n');
            block(out, "", output.trim_matches('\n'));
        }
    }
}

/// Between more backquotes than there are inside.
fn block(out: &mut String, language: &str, text: &str) {
    let fence = "`".repeat(longest(text).max(2) + 1);
    let _ = write!(out, "{fence}{language}\n{text}\n{fence}\n");
}

fn code(text: &str) -> String {
    if text.is_empty() {
        return String::new();
    }
    let text = text.replace('\n', " ⏎ ");
    let fence = "`".repeat(longest(&text) + 1);
    if text.starts_with('`') || text.ends_with('`') {
        format!("{fence} {text} {fence}")
    } else {
        format!("{fence}{text}{fence}")
    }
}

fn longest(text: &str) -> usize {
    text.split(|c| c != '`').map(str::len).max().unwrap_or(0)
}

/// Text of yours that is not Markdown.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if matches!(c, '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '#') {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_report() {
        let folder = std::env::temp_dir().join(format!("nosh-export-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("output")).unwrap();
        std::fs::write(
            log::output_file(&folder, 2),
            "\x1b[32mSMB\x1b[0m  corp\\svc ```\r\n",
        )
        .unwrap();
        let at = |clock: &str| Stamp::parse(&format!("2026-12-{clock}")).unwrap();
        let entry = |id, clock, took, status, command: &str| Entry {
            id,
            started: at(clock),
            took,
            status,
            target: "10.10.11.42".to_owned(),
            shell: "pts/1.1".to_owned(),
            dir: "/work".into(),
            command: command.to_owned(),
        };
        let seconds = |s| Some(Duration::from_secs(s));
        let report = Report {
            name: "olmeca".to_owned(),
            engagement: Engagement {
                targets: vec!["10.10.11.42".to_owned()],
                scope: vec!["!10.10.11.1".to_owned(), "de 9 a 18".to_owned()],
                ..Engagement::default()
            },
            folder: folder.clone(),
            entries: vec![
                entry(
                    1,
                    "26 10:00:00",
                    seconds(252),
                    Some(0),
                    "nmap -p- $TARGET | tee a",
                ),
                entry(2, "26 10:10:00", seconds(2), Some(1), "echo `id`\nid"),
                entry(3, "27 09:00:00", None, None, "sleep 9"),
            ],
            notes: vec![Note {
                when: at("26 10:05:00"),
                target: String::new(),
                text: "el puerto 445 | abierto".to_owned(),
            }],
            evidence: [(2, "Ejecución como svc_web".to_owned())].into(),
        };
        let zone = at("26 10:00:00").zone();
        let wanted = format!(
            "# olmeca\n\n2026-12-26 – 2026-12-27 ({zone})\n\n## Targets\n\n- `10.10.11.42`\n\n\
             ## Alcance\n\n- `10.10.11.1` (fuera)\n- de 9 a 18\n\n## Bitácora\n\n\
             | # | Inicio | Orden | Target | Duración | Código |\n|--:|---|---|---|--:|--:|\n\
             | 1 | 2026-12-26 10:00:00 | `nmap -p- $TARGET \\| tee a` | 10.10.11.42 | 4m 12s | 0 |\n\
             | | 10:05:00 | el puerto 445 \\| abierto |  | | |\n\
             | 2 | 10:10:00 | ``echo `id` ⏎ id`` | 10.10.11.42 | 2.0s | 1 |\n\
             | 3 | 2026-12-27 09:00:00 | `sleep 9` | 10.10.11.42 |  |  |\n\n\
             ## Evidencia\n\n### 2. Ejecución como svc\\_web\n\n\
             2026-12-26 10:10:00 ({zone}) · 2.0s · código 1 · `10.10.11.42` · `/work`\n\n\
             ```sh\necho `id`\nid\n```\n\n````\nSMB  corp\\svc ```\n````\n"
        );
        assert_eq!(markdown(&report), wanted);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
