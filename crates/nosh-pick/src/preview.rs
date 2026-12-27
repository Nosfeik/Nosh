//! What is seen to the right of the list, of the line the ghost is on.
//!
//! Made in a thread of its own: a disk can be slow. Only ordinary files are
//! opened, and only their start is read.

use crate::source::Show;
use crate::ui::Terms;
use crate::ui::line::{Ink, Line, cut, tame, width};
use crate::wordlists::Counts;
use crate::words::{count, moment, say, size};
use nosh_config::{Config, File, Mode, Style};
use nosh_core::{PROTOCOL, VERSION, runtime};
use nosh_daemon::Client;
use nosh_spec::{Template, TemplatePiece, templates};
use nosh_tools::{Lang, Wear, What, paint};
use std::fs::Metadata;
use std::io::Read;
use std::ops::Range;
use std::os::unix::fs::{FileTypeExt, MetadataExt, OpenOptionsExt};
use std::path::Path;

/// How much of a file is read to show how it starts.
const HEAD: usize = 32 * 1024;

pub fn make(
    show: &Show,
    wide: usize,
    rows: usize,
    counts: &Counts,
    painter: &mut Painter,
) -> Vec<Line> {
    let mut page = Page {
        wide,
        rows,
        lines: Vec::new(),
    };
    match show {
        Show::Nothing => {}
        Show::Path(path) => page.path(path, None, counts, &painter.wear),
        Show::Wordlist(path, purpose) => page.path(path, Some(purpose), counts, &painter.wear),
        Show::Command(facts, line) => {
            page.facts(facts);
            page.painted(line, &painter.paint(line));
        }
        Show::Template(at) => {
            let Some(template) = templates().get(*at) else {
                return page.lines;
            };
            page.wrap(Ink::Title, template.tool);
            page.facts(&[template.category.to_owned()]);
            page.template(template);
        }
    }
    page.lines.truncate(rows);
    page.lines
}

/// Paints command lines with the colors of the shell: the daemon does it, as
/// it does with the line that is being typed. Without it they have none.
pub struct Painter {
    terms: Terms,
    /// Files and folders, as `bat` and `lsd` have them.
    wear: Wear,
    client: Option<Client>,
    tried: bool,
}

impl Painter {
    pub fn new(terms: Terms) -> Self {
        let file = nosh_config::path().and_then(|path| File::open(&path).ok());
        let config = file.map(|file| file.config().with(&terms.variables));
        Self::with(terms, config.unwrap_or_default())
    }

    fn with(terms: Terms, mut config: Config) -> Self {
        config.look = terms.look.clone();
        let mode = terms.mode.or(terms.system).unwrap_or(Mode::Dark);
        Self {
            wear: Wear::new(&config, mode, terms.depth),
            terms,
            client: None,
            tried: false,
        }
    }

    fn paint(&mut self, line: &str) -> Vec<(Range<usize>, Style)> {
        if !self.tried {
            self.tried = true;
            self.client = Client::connect(&runtime::dir())
                .ok()
                .and_then(|mut client| {
                    let mut hello = vec![
                        VERSION.as_bytes().to_vec(),
                        PROTOCOL.to_string().into_bytes(),
                    ];
                    hello.extend(self.terms.context());
                    client.ask("hello", &hello).ok().map(|_| client)
                });
        }
        let Some(client) = &mut self.client else {
            return Vec::new();
        };
        // The cursor far away: the line is done.
        let Ok(answer) = client.ask("highlight", &["99999999", line, ""]) else {
            self.client = None;
            return Vec::new();
        };
        let palette = self.terms.palette();
        let regions = answer.text(0);
        let regions = regions.lines().filter_map(|region| {
            let mut parts = region.split(' ');
            let (from, to) = (parts.next()?.parse().ok()?, parts.next()?.parse().ok()?);
            let mut style = Style::parse(parts.next()?, &palette)?;
            // It ran: that something is not there now says nothing.
            if style.underline {
                style = Style::parse("text", &palette)?;
            }
            Some((from..to, style))
        });
        regions.collect()
    }
}

struct Page {
    wide: usize,
    rows: usize,
    lines: Vec<Line>,
}

impl Page {
    fn left(&self) -> usize {
        self.rows.saturating_sub(self.lines.len())
    }

    fn line(&mut self, ink: Ink, text: &str) {
        let mut line = Line::default();
        line.fit(ink, text, self.wide);
        self.lines.push(line);
    }

    /// One line made of pieces, cut where it does not fit.
    fn pieces<'a>(&mut self, pieces: impl Iterator<Item = (Ink, &'a str)>) {
        let mut line = Line::default();
        // The last one that fits with a `…` after it.
        let mut kept = None;
        for (ink, c) in pieces.flat_map(|(ink, text)| text.chars().map(move |c| (ink, c))) {
            let wide = line.width + width(tame(c));
            if wide >= self.wide && kept.is_none() {
                kept = Some(line.clone());
            }
            if wide > self.wide {
                line = kept.unwrap_or_default();
                line.push(Ink::Text, "…");
                break;
            }
            line.letter(ink, c);
        }
        self.lines.push(line);
    }

    /// All of the text, in as many lines as it takes.
    fn wrap(&mut self, ink: Ink, text: &str) {
        let mut line = Line::default();
        for c in text.chars() {
            if line.width + width(tame(c)) > self.wide {
                self.lines.push(std::mem::take(&mut line));
                if self.left() == 0 {
                    return;
                }
            }
            line.letter(ink, c);
        }
        self.lines.push(line);
    }

    /// A command line with its colors.
    fn painted(&mut self, text: &str, regions: &[(Range<usize>, Style)]) {
        let mut line = Line::default();
        for (at, c) in text.char_indices() {
            if self.left() == 0 {
                return;
            }
            if c == '\n' || line.width + width(tame(c)) > self.wide {
                self.lines.push(std::mem::take(&mut line));
            }
            if c != '\n' {
                let style = regions.iter().rev().find(|r| r.0.contains(&at));
                line.letter(style.map_or(Ink::Text, |r| Ink::Own(r.1)), c);
            }
        }
        self.lines.push(line);
    }

    /// The line of a template, with its holes marked.
    fn template(&mut self, template: &Template) {
        let mut line = Line::default();
        for piece in template.pieces() {
            let (ink, text) = match &piece {
                TemplatePiece::Text(text) => (Ink::Text, text.as_str()),
                TemplatePiece::Hole(hole) if hole.default.is_empty() => (Ink::Chip, hole.label()),
                TemplatePiece::Hole(hole) => (Ink::Chip, hole.default),
            };
            for c in text.chars() {
                if line.width + width(tame(c)) > self.wide {
                    self.lines.push(std::mem::take(&mut line));
                }
                line.letter(ink, c);
            }
        }
        self.lines.push(line);
    }

    fn facts(&mut self, facts: &[String]) {
        let facts: Vec<&str> = facts
            .iter()
            .map(String::as_str)
            .filter(|f| !f.is_empty())
            .collect();
        if !facts.is_empty() {
            self.line(Ink::Dim, &facts.join("  "));
        }
        if !self.lines.is_empty() {
            self.lines.push(Line::default());
        }
    }

    fn path(&mut self, path: &Path, purpose: Option<&str>, counts: &Counts, wear: &Wear) {
        let name = path
            .file_name()
            .unwrap_or(path.as_os_str())
            .to_string_lossy();
        let link = std::fs::read_link(path).ok();
        let meta = match std::fs::metadata(path) {
            Ok(meta) => meta,
            Err(_) => {
                self.line(Ink::Title, &name);
                match link {
                    Some(to) => self.line(Ink::Error, &format!("→ {}", to.display())),
                    None => self.line(Ink::Error, say("ya no está", "gone")),
                }
                return;
            }
        };
        let link = link
            .map(|to| format!("→ {}", to.display()))
            .unwrap_or_default();
        if meta.is_dir() {
            self.line(Ink::Title, &format!("{name}/"));
            self.folder(path, &link, wear);
            return;
        }
        self.line(Ink::Title, &name);
        if !meta.is_file() {
            let kind = meta.file_type();
            let kind = if kind.is_socket() {
                "socket"
            } else if kind.is_fifo() {
                "fifo"
            } else {
                say("dispositivo", "device")
            };
            self.facts(&[kind.to_owned(), link]);
            return;
        }
        let head = head(path);
        let binary = head
            .as_deref()
            .map(|head| kind_of(head, path))
            .unwrap_or_default();
        let mut facts = Vec::new();
        match purpose {
            Some(purpose) => {
                // A big one is not counted before showing how it starts.
                let lines = counts.known(path, &meta).or_else(|| {
                    let small = meta.size() < 8 << 20 && binary.is_none();
                    small.then(|| counts.lines(path, &meta))
                });
                if let Some(lines) = lines {
                    let word = if lines == 1 {
                        say("línea", "line")
                    } else {
                        say("líneas", "lines")
                    };
                    facts.push(format!("{} {word}", count(lines)));
                }
                facts.push(size(meta.size()));
                facts.push(purpose.to_owned());
            }
            None => facts.extend([size(meta.size()), moment(meta.mtime())]),
        }
        if let Some(kind) = &binary {
            facts.insert(0, kind.clone());
        }
        facts.push(link);
        self.facts(&facts);
        match head {
            None => self.line(Ink::Error, say("sin permiso", "not allowed")),
            Some(head) if binary.is_none() => {
                let text = String::from_utf8_lossy(&head);
                let lang = match purpose {
                    Some(_) => Lang::Text,
                    None => Lang::of(path, &text),
                };
                let start: Vec<&str> = text.lines().take(self.left()).collect();
                for pieces in paint(lang, &start.join("\n")) {
                    let pieces = pieces.iter().map(|(role, text)| {
                        let style = wear.role(*role);
                        (own(style), text.as_str())
                    });
                    self.pieces(pieces);
                }
            }
            Some(_) => {}
        }
    }

    /// Folders first, in as many columns as fit.
    fn folder(&mut self, path: &Path, link: &str, wear: &Wear) {
        let Ok(entries) = std::fs::read_dir(path) else {
            self.line(Ink::Error, say("sin permiso", "not allowed"));
            return;
        };
        let mut all = 0;
        let mut names: Vec<(bool, String)> = Vec::new();
        for entry in entries.flatten() {
            all += 1;
            if all <= 5000 {
                let folder = entry.file_type().is_ok_and(|t| t.is_dir());
                let name = entry.file_name().to_string_lossy().into_owned();
                names.push((!folder, if folder { name + "/" } else { name }));
            }
        }
        let word = if all == 1 {
            say("elemento", "item")
        } else {
            say("elementos", "items")
        };
        self.facts(&[format!("{} {word}", count(all)), link.to_owned()]);
        // Hidden ones after the others.
        names.sort_unstable_by(|a, b| {
            (a.0, a.1.starts_with('.'), &a.1).cmp(&(b.0, b.1.starts_with('.'), &b.1))
        });
        let rows = self.left().max(1);
        let column = names
            .iter()
            .take(rows * 2)
            .map(|n| crate::ui::line::wide(&n.1))
            .max()
            .unwrap_or(1)
            .clamp(8, self.wide.max(8));
        let columns = ((self.wide + 2) / (column + 2)).max(1);
        for row in 0..rows.min(names.len()) {
            let mut line = Line::default();
            for (place, name) in names
                .iter()
                .skip(row)
                .step_by(rows)
                .take(columns)
                .enumerate()
            {
                line.fill(place * (column + 2));
                let bare = name.1.trim_end_matches('/');
                let ink = own(wear.name(What::of(&path.join(bare)), bare));
                line.push(ink, &cut(&name.1, column));
            }
            self.lines.push(line);
        }
    }
}

/// What has no color of its own is written as the rest of the picker.
fn own(style: Style) -> Ink {
    if style == Style::default() {
        Ink::Text
    } else {
        Ink::Own(style)
    }
}

/// The start of a file, if it can be read.
fn head(path: &Path) -> Option<Vec<u8>> {
    // It was an ordinary file a moment ago; if it became a pipe, this does
    // not wait for the other end.
    let file = std::fs::File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY)
        .open(path)
        .ok()?;
    if !file.metadata().as_ref().is_ok_and(Metadata::is_file) {
        return None;
    }
    let mut head = Vec::with_capacity(HEAD);
    file.take(HEAD as u64).read_to_end(&mut head).ok()?;
    // A letter cut in half at the end is not an error.
    if head.len() == HEAD
        && let Some(end) = memchr::memrchr(b'\n', &head)
    {
        head.truncate(end + 1);
    }
    Some(head)
}

/// What a file that is not text is.
fn kind_of(head: &[u8], path: &Path) -> Option<String> {
    const KINDS: &[(&[u8], &str)] = &[
        (b"\x7fELF", "ELF"),
        (b"MZ", "PE"),
        (b"\x89PNG", "PNG"),
        (b"\xff\xd8\xff", "JPEG"),
        (b"GIF8", "GIF"),
        (b"%PDF", "PDF"),
        (b"\x1f\x8b", "gzip"),
        (b"BZh", "bzip2"),
        (b"\xfd7zXZ", "xz"),
        (b"\x28\xb5\x2f\xfd", "zstd"),
        (b"7z\xbc\xaf", "7z"),
        (b"Rar!", "RAR"),
        (b"SQLite format 3", "SQLite"),
        (b"dex\n", "DEX"),
        (b"\xca\xfe\xba\xbe", "Java"),
        (b"\xd4\xc3\xb2\xa1", "pcap"),
        (b"\x0a\x0d\x0d\x0a", "pcapng"),
        (b"ID3", "MP3"),
        (b"OggS", "Ogg"),
        (b"fLaC", "FLAC"),
        (b"\x1a\x45\xdf\xa3", "Matroska"),
        (b"\x05\x04\x00\x00", "ccache"),
    ];
    if head.starts_with(b"PK\x03\x04") {
        let end = path.extension().and_then(|e| e.to_str()).unwrap_or("zip");
        return Some(end.to_uppercase());
    }
    if let Some((_, name)) = KINDS.iter().find(|(start, _)| head.starts_with(start)) {
        return Some((*name).to_owned());
    }
    if head.get(4..8) == Some(b"ftyp") {
        return Some("MP4".to_owned());
    }
    let odd = head.iter().take(4096).filter(|b| **b == 0).count();
    (odd > 0).then(|| say("binario", "binary").to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(lines: &[Line]) -> Vec<String> {
        lines
            .iter()
            .map(|l| l.spans.iter().map(|s| s.1.as_str()).collect::<String>())
            .collect()
    }

    #[test]
    fn each_thing_shows_what_it_is() {
        let dir = std::env::temp_dir().join(format!("nosh-preview-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("list.txt"), "admin\nroot\x1b[2J\nñu\n").unwrap();
        std::fs::write(dir.join("app.apk"), b"PK\x03\x04....").unwrap();
        std::os::unix::fs::symlink("nowhere", dir.join("link")).unwrap();
        let counts = Counts::default();
        let see = |show: Show| {
            text(&make(
                &show,
                40,
                10,
                &counts,
                &mut Painter::with(Terms::default(), Config::default()),
            ))
        };

        let list = see(Show::Wordlist(dir.join("list.txt"), "Usuarios".into()));
        assert_eq!(list[..3], ["list.txt", "3 líneas  19B  Usuarios", ""]);
        assert_eq!(list[3..], ["admin", "root\u{241b}[2J", "ñu"]);
        assert!(see(Show::Path(dir.join("app.apk")))[1].starts_with("APK  8B  "));
        assert_eq!(see(Show::Path(dir.join("link")))[1], "→ nowhere");
        assert_eq!(see(Show::Path(dir.join("none")))[1], "ya no está");
        let folder = see(Show::Path(dir.clone()));
        assert_eq!(
            folder[1..],
            ["4 elementos", "", "sub/", "app.apk", "link", "list.txt"]
        );
        // With the colors of `bat`, and never wider than its place.
        std::fs::write(
            dir.join("a.sh"),
            format!("echo \"{}\"\nls\n", "x".repeat(60)),
        )
        .unwrap();
        let mut painter = Painter::with(Terms::default(), Config::default());
        let wear = painter.wear.clone();
        let show = Show::Path(dir.join("a.sh"));
        let file = make(&show, 40, 10, &counts, &mut painter);
        let command = Ink::Own(wear.role(nosh_tools::Role::Command));
        assert_eq!(file[3].spans[0], (command, "echo".to_owned()));
        assert_eq!(file[3].width, 40);
        assert_eq!(file[4].spans, [(command, "ls".to_owned())]);
        // Never waits for a pipe.
        let kind = see(Show::Path("/dev/null".into()));
        assert_eq!(kind[1], "dispositivo");
        let long = make(
            &Show::Command(vec!["ayer".into()], format!("{}\nb", "x".repeat(95))),
            40,
            10,
            &counts,
            &mut Painter {
                tried: true,
                ..Painter::with(Terms::default(), Config::default())
            },
        );
        let sizes: Vec<usize> = long.iter().map(|l| l.width).collect();
        assert_eq!(sizes, [4, 0, 40, 40, 15, 1]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
