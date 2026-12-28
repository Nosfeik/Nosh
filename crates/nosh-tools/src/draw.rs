//! A listing and a file as `lsd` and `bat` draw them, without running them:
//! the lab holds one beside the other. For the menu, with a folder and two
//! files that are made up, and for the pickers with the real ones.

use crate::bat::Parts;
use crate::code::{Lang, paint};
use crate::lsd::merged;
use crate::wear::{Detail, Wear, What};
use crate::yaml::Yaml;
use nosh_config::{Color, Config, Icons, Style};
use unicode_width::UnicodeWidthStr;

/// Pieces of text with their style.
pub type Line = Vec<(Style, String)>;

/// The columns a line takes.
pub fn width(line: &Line) -> usize {
    line.iter().map(|piece| piece.1.width()).sum()
}

/// What to draw beside a setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sample {
    List,
    Tree,
    Script,
    Json,
}

impl Sample {
    /// The lines of one, with the settings as they would be. `now` is the time
    /// to count the dates from, in seconds.
    pub fn draw(
        self,
        wear: &Wear,
        config: &Config,
        yours: &Yours,
        wide: usize,
        now: i64,
    ) -> Vec<Line> {
        let around = Around {
            parts: Parts::new(&config.tools, &yours.bat),
            wide,
        };
        match self {
            Self::List => list(wear, config, yours, now),
            Self::Tree => tree(wear, config, &yours.lsd),
            Self::Script => file(wear, &around, SCRIPT.0, SCRIPT.1),
            Self::Json => file(wear, &around, JSON.0, JSON.1),
        }
    }
}

/// What a sample has of yours.
#[derive(Debug, Clone)]
pub struct Yours {
    /// The text of the settings you have for each program, or nothing.
    pub lsd: String,
    pub bat: String,
    /// Who the files are of.
    pub user: String,
}

impl Default for Yours {
    fn default() -> Self {
        Self {
            lsd: String::new(),
            bat: String::new(),
            user: "kali".to_owned(),
        }
    }
}

/// The sample that shows what a setting of the tools does.
pub fn shown(key: &str) -> Sample {
    match key {
        "lsd" | "ls-colors" | "alias-ls" | "alias-ll" | "alias-la" => Sample::List,
        "alias-lt" => Sample::Tree,
        key if key.starts_with("list-") => Sample::List,
        _ => Sample::Script,
    }
}

pub const SCRIPT: (&str, &str) = (
    "puertos.sh",
    r#"#!/usr/bin/env bash
# Los puertos abiertos de un escaneo.
file=${1:-nmap/initial.gnmap}
total=0

for port in 22 80 443; do
  if grep -q "$port/open" "$file"; then
    echo "$TARGET:$port"
  fi
done
curl -s "http://$TARGET/api" | jq '.name' > salida.json
"#,
);

pub const JSON: (&str, &str) = (
    "salida.json",
    r#"{
  "host": "10.10.10.5",
  "ports": [22, 80, 443],
  "alive": true,
  "domain": null,
  "note": "usuario\tadmin"
}
"#,
);

/// Something in a folder.
#[derive(Debug, Clone, Copy)]
pub struct Entry {
    pub name: &'static str,
    pub what: What,
    /// Where a link goes.
    pub to: &'static str,
    pub mode: u32,
    pub bytes: u64,
    /// How many seconds ago it changed.
    pub old: i64,
    /// Staged and not, as `lsd` writes them.
    pub git: &'static str,
}

const HOUR: i64 = 3600;
const DAY: i64 = 24 * HOUR;

const fn entry(
    name: &'static str,
    what: What,
    mode: u32,
    bytes: u64,
    old: i64,
    git: &'static str,
) -> Entry {
    Entry {
        name,
        what,
        to: "",
        mode,
        bytes,
        old,
        git,
    }
}

/// The folder of the samples.
pub const FOLDER: &[Entry] = &[
    entry("loot", What::Dir, 0o755, 4096, 2 * HOUR, ".."),
    entry("nmap", What::Dir, 0o755, 4096, 3 * DAY, ".."),
    entry("app.apk", What::File, 0o644, 54_525_952, 21 * DAY, ".."),
    entry(
        "backup.zip",
        What::File,
        0o600,
        1_610_612_736,
        90 * DAY,
        ".I",
    ),
    entry(
        "captura.pcap",
        What::File,
        0o644,
        18_874_368,
        5 * HOUR,
        ".?",
    ),
    Entry {
        to: "/etc/hosts",
        ..entry("hosts", What::Link, 0o777, 10, 4 * DAY, "--")
    },
    entry("id_rsa.pem", What::File, 0o600, 2602, 20 * 60, ".?"),
    entry("notas.md", What::File, 0o644, 13_312, 10 * 60, ".M"),
    entry(
        "puertos.sh",
        What::Exec,
        0o755,
        SCRIPT.1.len() as u64,
        30 * 60,
        "M.",
    ),
];

/// What the tree of the samples has inside each folder.
pub const INSIDE: &[(&str, &[(&str, What)])] = &[
    (
        "loot",
        &[("hashes.txt", What::File), ("web.kdbx", What::File)],
    ),
    (
        "nmap",
        &[("initial.gnmap", What::File), ("initial.xml", What::File)],
    ),
];

/// How the names of a listing are drawn.
struct Names<'a> {
    wear: &'a Wear,
    /// None, one for each kind, or also by the end of the name.
    icons: Option<&'static str>,
    drawn: Icons,
    gap: String,
    arrow: String,
}

impl<'a> Names<'a> {
    fn new(wear: &'a Wear, config: &Config, yaml: &Yaml) -> Self {
        let never = yaml.get("icons.when").as_deref() == Some("never");
        let unicode = yaml.get("icons.theme").as_deref() == Some("unicode");
        Self {
            wear,
            icons: match (never, unicode) {
                (true, _) => None,
                (_, true) => Some("unicode"),
                _ => Some("fancy"),
            },
            drawn: Icons::new(&config.tools.drawn),
            gap: yaml
                .get("icons.separator")
                .unwrap_or_else(|| " ".to_owned()),
            arrow: yaml
                .get("symlink-arrow")
                .unwrap_or_else(|| "\u{21d2}".to_owned()),
        }
    }

    fn icon(&self, name: &str, what: What) -> &str {
        let of = |kind| self.drawn.of(name).unwrap_or(kind);
        let (nerd, unicode) = match what {
            What::Dir | What::Open => (of("\u{f115}"), "\u{1f4c2}"),
            What::Link | What::Broken => ("\u{f481}", "\u{1f516}"),
            What::Pipe => ("\u{f0232}", "\u{1f4e9}"),
            What::Socket => ("\u{f01a8}", "\u{1f4ec}"),
            What::Device => ("\u{e601}", "\u{1f5a8}"),
            What::Exec | What::Suid => (of("\u{f489}"), "\u{1f3d7} "),
            What::File => (of("\u{f016}"), "\u{1f4c4}"),
        };
        if self.icons == Some("unicode") {
            unicode
        } else {
            nerd
        }
    }

    fn draw(&self, name: &str, what: What, to: &str, out: &mut Line) {
        let style = self.wear.name(what, name);
        let icon = match self.icons {
            Some(_) => format!("{}{}", self.icon(name, what), self.gap),
            None => String::new(),
        };
        out.push((style, format!("{icon}{name}")));
        if !to.is_empty() {
            out.push((Style::default(), format!(" {} ", self.arrow)));
            out.push((style, to.to_owned()));
        }
    }
}

/// `lsd -1` of some names, in the order they come.
pub fn names(wear: &Wear, config: &Config, yours: &Yours, all: &[(&str, What)]) -> Vec<Line> {
    let names = Names::new(wear, config, &merged(config, &yours.lsd));
    let draw = |(name, what): &(&str, What)| {
        let mut line = Line::new();
        names.draw(name, *what, "", &mut line);
        line
    };
    all.iter().map(draw).collect()
}

/// `lsd -l` of the sample folder.
pub fn list(wear: &Wear, config: &Config, yours: &Yours, now: i64) -> Vec<Line> {
    let yaml = merged(config, &yours.lsd);
    let mut all = FOLDER.to_vec();
    sort(&mut all, &yaml);
    let mut blocks = yaml.list("blocks");
    if blocks.is_empty() {
        let usual = ["permission", "user", "group", "size", "date", "name"];
        blocks = usual.map(str::to_owned).to_vec();
    }
    let names = Names::new(wear, config, &yaml);
    let mut columns: Vec<Vec<Line>> = blocks
        .iter()
        .map(|block| match block.as_str() {
            "user" => owner(wear, Detail::User, &yours.user, all.len()),
            "group" => owner(wear, Detail::Group, &yours.user, all.len()),
            block => column(block, &all, wear, &yaml, &names, now),
        })
        .collect();
    if yaml.get("header").as_deref() == Some("true") {
        for (block, cells) in blocks.iter().zip(&mut columns) {
            let title = HEADS.iter().find(|h| h.0 == block).map_or("", |h| h.1);
            let style = Style {
                underline: true,
                ..Style::default()
            };
            // In the middle of its column, as `lsd` has it.
            let room = cells.iter().map(width).max().unwrap_or(0);
            let mut line = Line::new();
            blank(&mut line, room.saturating_sub(title.len()) / 2);
            line.push((style, title.to_owned()));
            cells.insert(0, line);
        }
    }
    let rows = columns.first().map_or(0, Vec::len);
    let mut out = vec![Line::new(); rows];
    for (at, cells) in columns.iter().enumerate() {
        let wide = cells.iter().map(width).max().unwrap_or(0);
        let last = at + 1 == columns.len();
        for (line, cell) in out.iter_mut().zip(cells) {
            line.extend(cell.iter().cloned());
            if !last {
                blank(line, wide + 1 - width(cell));
            }
        }
    }
    out
}

const HEADS: &[(&str, &str)] = &[
    ("permission", "Permissions"),
    ("user", "User"),
    ("group", "Group"),
    ("context", "Context"),
    ("size", "Size"),
    ("date", "Date Modified"),
    ("name", "Name"),
    ("inode", "INode"),
    ("links", "Links"),
    ("git", "Git"),
];

fn blank(line: &mut Line, many: usize) {
    line.push((Style::default(), " ".repeat(many)));
}

fn sort(all: &mut [Entry], yaml: &Yaml) {
    let end = |e: &Entry| e.name.rsplit_once('.').map(|n| n.1);
    match yaml.get("sorting.column").as_deref() {
        Some("time") => all.sort_by_key(|e| e.old),
        Some("size") => all.sort_by_key(|e| std::cmp::Reverse(e.bytes)),
        Some("extension") => all.sort_by_key(|e| (end(e), e.name)),
        _ => all.sort_by_key(|e| e.name),
    }
    if yaml.get("sorting.reverse").as_deref() == Some("true") {
        all.reverse();
    }
    let dir = |e: &Entry| e.what == What::Dir;
    match yaml.get("sorting.dir-grouping").as_deref() {
        Some("first") => all.sort_by_key(|e| !dir(e)),
        Some("last") => all.sort_by_key(dir),
        _ => {}
    }
}

fn column(
    block: &str,
    all: &[Entry],
    wear: &Wear,
    yaml: &Yaml,
    names: &Names<'_>,
    now: i64,
) -> Vec<Line> {
    let one = |detail, text: &str| vec![(wear.detail(detail), text.to_owned())];
    match block {
        "permission" => {
            let octal = yaml.get("permission").as_deref() == Some("octal");
            all.iter().map(|e| permission(e, wear, octal)).collect()
        }
        "size" => {
            let how = yaml.get("size");
            let how = how.as_deref().unwrap_or("default");
            let sizes: Vec<_> = all.iter().map(|e| size(e.bytes, how)).collect();
            let wide = sizes.iter().map(|s| s.0.len()).max().unwrap_or(0);
            let draw = |(e, (value, unit)): (&Entry, &(String, &str))| {
                let style = wear.detail(match e.bytes {
                    0x4000_0000.. => Detail::Large,
                    0x10_0000.. => Detail::Medium,
                    _ => Detail::Small,
                });
                let mut line = Line::new();
                blank(&mut line, wide - value.len());
                line.push((style, value.clone()));
                if how != "short" {
                    blank(&mut line, 1);
                }
                line.push((style, (*unit).to_owned()));
                line
            };
            all.iter().zip(&sizes).map(draw).collect()
        }
        "date" => {
            let how = yaml.get("date");
            let how = how.as_deref().unwrap_or("date");
            let draw = |e: &Entry| {
                let detail = if e.old < HOUR {
                    Detail::Hour
                } else if e.old < DAY {
                    Detail::Day
                } else {
                    Detail::Older
                };
                one(detail, &date(now, e.old, how))
            };
            all.iter().map(draw).collect()
        }
        "git" => {
            let draw = |e: &Entry| {
                let piece = |c: char| {
                    let detail = match c {
                        'M' => Detail::GitModified,
                        'N' => Detail::GitAdded,
                        '?' => Detail::GitNew,
                        'I' => Detail::GitIgnored,
                        '-' => Detail::GitNone,
                        _ => Detail::GitSame,
                    };
                    (wear.detail(detail), c.to_string())
                };
                e.git.chars().map(piece).collect()
            };
            all.iter().map(draw).collect()
        }
        "links" => all
            .iter()
            .map(|e| match e.what {
                What::Dir => one(Detail::Links, "2"),
                _ => one(Detail::Links, "1"),
            })
            .collect(),
        "inode" => {
            let draw = |at: usize| one(Detail::Inode, &(180_431 + at * 7).to_string());
            (0..all.len()).map(draw).collect()
        }
        "name" => {
            let draw = |e: &Entry| {
                let mut line = Line::new();
                names.draw(e.name, e.what, e.to, &mut line);
                line
            };
            all.iter().map(draw).collect()
        }
        _ => all.iter().map(|_| Line::new()).collect(),
    }
}

fn owner(wear: &Wear, detail: Detail, user: &str, rows: usize) -> Vec<Line> {
    vec![vec![(wear.detail(detail), user.to_owned())]; rows]
}

fn permission(entry: &Entry, wear: &Wear, octal: bool) -> Line {
    if octal {
        let text = format!("{:04o}", entry.mode);
        return vec![(wear.detail(Detail::Octal), text)];
    }
    let kind = match entry.what {
        What::Dir | What::Open => "d",
        What::Link | What::Broken => "l",
        What::Pipe => "|",
        What::Socket => "s",
        What::Device => "c",
        _ => ".",
    };
    let mut line = vec![(wear.name(entry.what, ""), kind.to_owned())];
    for shift in [6, 3, 0] {
        let bits = entry.mode >> shift;
        for (bit, letter, detail) in [
            (4, "r", Detail::Read),
            (2, "w", Detail::Write),
            (1, "x", Detail::Exec),
        ] {
            line.push(if bits & bit != 0 {
                (wear.detail(detail), letter.to_owned())
            } else {
                (wear.detail(Detail::NoAccess), "-".to_owned())
            });
        }
    }
    line
}

fn size(bytes: u64, how: &str) -> (String, &'static str) {
    if how == "bytes" {
        return (bytes.to_string(), "");
    }
    let units = [
        ("B", "B"),
        ("K", "KB"),
        ("M", "MB"),
        ("G", "GB"),
        ("T", "TB"),
    ];
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < units.len() {
        value /= 1024.0;
        unit += 1;
    }
    let value = match (unit, (value * 10.0).round() / 10.0) {
        (0, value) => format!("{value:.0}"),
        (_, value) if value < 10.0 => format!("{value:.1}"),
        (_, value) => format!("{value:.0}"),
    };
    let unit = units[unit];
    (value, if how == "short" { unit.0 } else { unit.1 })
}

fn date(now: i64, old: i64, how: &str) -> String {
    if how == "relative" {
        let (many, unit) = match old {
            _ if old < 60 => return "now".to_owned(),
            _ if old < HOUR => (old / 60, "minute"),
            _ if old < DAY => (old / HOUR, "hour"),
            _ if old < 7 * DAY => (old / DAY, "day"),
            _ if old < 30 * DAY => (old / (7 * DAY), "week"),
            _ => (old / (30 * DAY), "month"),
        };
        return match many {
            1 if unit == "hour" => "an hour ago".to_owned(),
            1 => format!("a {unit} ago"),
            _ => format!("{many} {unit}s ago"),
        };
    }
    let when = now - old;
    // SAFETY: all zeros is a tm; localtime_r fills it or says it could not.
    let mut at: libc::tm = unsafe { std::mem::zeroed() };
    // SAFETY: both pointers are to something alive.
    if unsafe { libc::localtime_r(&raw const when, &raw mut at) }.is_null() {
        return String::new();
    }
    let (year, month) = (at.tm_year + 1900, at.tm_mon + 1);
    let (day, hour, minute) = (at.tm_mday, at.tm_hour, at.tm_min);
    if how.starts_with('+') {
        // The one of `list-date = "iso"`; one of your own is drawn as this.
        return format!("{year}-{month:02}-{day:02} {hour:02}:{minute:02}");
    }
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let name = |names: &[&'static str], at: i32| {
        let found = usize::try_from(at).ok().and_then(|at| names.get(at));
        found.copied().unwrap_or("")
    };
    format!(
        "{} {} {day:>2} {hour:02}:{minute:02}:{:02} {year}",
        name(&DAYS, at.tm_wday),
        name(&MONTHS, at.tm_mon),
        at.tm_sec
    )
}

/// `lsd --tree` of the sample folder.
pub fn tree(wear: &Wear, config: &Config, yours: &str) -> Vec<Line> {
    let yaml = merged(config, yours);
    let names = Names::new(wear, config, &yaml);
    let edge = wear.detail(Detail::Edge);
    let mut top = Line::new();
    names.draw("olmeca", What::Dir, "", &mut top);
    let mut out = vec![top];
    let mut all = FOLDER.to_vec();
    sort(&mut all, &yaml);
    let branch = |last: bool| {
        if last {
            "\u{2514}\u{2500}\u{2500} "
        } else {
            "\u{251c}\u{2500}\u{2500} "
        }
    };
    for (at, entry) in all.iter().enumerate() {
        let last = at + 1 == all.len();
        let mut line = vec![(edge, branch(last).to_owned())];
        names.draw(entry.name, entry.what, entry.to, &mut line);
        out.push(line);
        let inside = INSIDE
            .iter()
            .find(|i| i.0 == entry.name)
            .map_or(&[][..], |i| i.1);
        for (at, (name, what)) in inside.iter().enumerate() {
            let before = if last { "    " } else { "\u{2502}   " };
            let text = format!("{before}{}", branch(at + 1 == inside.len()));
            let mut line = vec![(edge, text)];
            names.draw(name, *what, "", &mut line);
            out.push(line);
        }
    }
    out
}

/// What `bat` puts around a file, and the columns there are.
#[derive(Debug, Clone, Copy)]
pub struct Around {
    pub parts: Parts,
    pub wide: usize,
}

/// A text as `bat` shows it, one line for each of its own.
pub fn file(wear: &Wear, around: &Around, name: &str, text: &str) -> Vec<Line> {
    let Parts {
        numbers,
        grid,
        title,
        ..
    } = around.parts;
    let gutter = Style {
        fg: wear.token("faint"),
        ..Style::default()
    };
    let rule = |cross: char| {
        let text: String = (0..around.wide)
            .map(|at| {
                if numbers && at == 5 {
                    cross
                } else {
                    '\u{2500}'
                }
            })
            .collect();
        vec![(gutter, text)]
    };
    let mut out = Vec::new();
    if grid {
        out.push(rule('\u{252c}'));
    }
    if title {
        let mut line = Line::new();
        if numbers {
            blank(&mut line, 5);
            if grid {
                line.push((gutter, "\u{2502} ".to_owned()));
            }
        }
        line.push((Style::default(), "File: ".to_owned()));
        let bold = Style {
            bold: true,
            fg: Color::Default,
            ..Style::default()
        };
        line.push((bold, name.to_owned()));
        out.push(line);
        if grid {
            out.push(rule('\u{253c}'));
        }
    }
    let lang = Lang::of(std::path::Path::new(name), text);
    for (at, pieces) in paint(lang, text).into_iter().enumerate() {
        let mut line = Line::new();
        if numbers {
            line.push((gutter, format!("{:>4} ", at + 1)));
            if grid {
                line.push((gutter, "\u{2502} ".to_owned()));
            }
        }
        let styled = pieces
            .into_iter()
            .map(|(role, text)| (wear.role(role), text));
        line.extend(styled);
        out.push(line);
    }
    if grid {
        out.push(rule('\u{2534}'));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nosh_config::section::tools::SETTINGS;
    use nosh_config::{Depth, Mode};

    fn text(lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|l| l.iter().map(|p| p.1.as_str()).collect())
            .collect()
    }

    fn with(settings: &[(&str, &str)]) -> (Wear, Config) {
        let set = settings
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        let config = Config::default().with(&set);
        (Wear::new(&config, Mode::Dark, Depth::True), config)
    }

    #[test]
    fn the_columns_line_up() {
        let (wear, config) = with(&[("list-size", "short"), ("list-icons", "none")]);
        let lines = text(&list(&wear, &config, &Yours::default(), 1_798_396_419));
        assert_eq!(lines.len(), FOLDER.len());
        assert!(
            lines[0].starts_with(".rw-r--r-- kali kali  52M "),
            "{lines:?}"
        );
        assert!(lines[1].starts_with(".rw------- kali kali 1.5G "));
        assert!(lines[3].ends_with(" hosts \u{21d2} /etc/hosts"));
        let starts = lines.iter().map(|l| l.find("kali 4.0K").is_some());
        assert_eq!(starts.filter(|s| *s).count(), 2);
    }

    #[test]
    fn every_choice_is_seen() {
        let yours = Yours::default();
        for setting in SETTINGS {
            // What they do is not of the drawing.
            let unseen = [
                "lsd",
                "bat",
                "ls-colors",
                "bat-paging",
                "bat-wrap",
                "bat-changes",
            ];
            if unseen.contains(&setting.key) || setting.key.starts_with("alias-") {
                continue;
            }
            let mut seen = Vec::new();
            for choice in setting.choices.iter().filter(|c| c.value != "auto") {
                let (wear, config) = with(&[(setting.key, choice.value)]);
                let sample = shown(setting.key);
                let lines = sample.draw(&wear, &config, &yours, 60, 1_798_396_419);
                assert!(!seen.contains(&lines), "{} = {}", setting.key, choice.value);
                seen.push(lines);
            }
        }
    }

    #[test]
    fn sizes_and_ages() {
        for (bytes, how, want) in [
            (318, "default", ("318", "B")),
            (2602, "default", ("2.5", "KB")),
            (54_525_952, "short", ("52", "M")),
            (13_312, "bytes", ("13312", "")),
        ] {
            assert_eq!(size(bytes, how), (want.0.to_owned(), want.1));
        }
        assert_eq!(date(0, 5 * HOUR, "relative"), "5 hours ago");
        assert_eq!(date(0, 21 * DAY, "relative"), "3 weeks ago");
    }
}
