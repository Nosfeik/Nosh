//! The wordlists of this machine: the known collections (`specs/datos/
//! wordlists.json`) and your own folders, by what they are for.

use crate::disk;
use crate::engine::Desk;
use crate::files::name_of;
use crate::index::skip::expand;
use crate::list::{Feed, List};
use crate::source::{Answer, Describe, Item, Listed, Show, Source};
use crate::visits::{self, Visit};
use crate::words::{self, count, size};
use nosh_spec::wordlists::{purposes, roots};
use std::collections::{HashMap, HashSet};
use std::ffi::OsString;
use std::fs::Metadata;
use std::io::Read;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

/// How many lines each file has: counted once, and again only if it changes.
#[derive(Default)]
pub struct Counts {
    known: Mutex<Known>,
}

#[derive(Default)]
struct Known {
    /// Date, size and lines.
    lines: HashMap<PathBuf, (i64, u64, u64)>,
    changed: bool,
}

impl Counts {
    fn file(home: &Path) -> PathBuf {
        disk::cache(home).join("lines")
    }

    pub fn load(home: &Path) -> Self {
        let bytes = std::fs::read(Self::file(home)).unwrap_or_default();
        let lines = bytes
            .split(|b| *b == 0)
            .filter_map(|line| {
                let mut parts = line.splitn(4, |b| *b == b' ');
                let mut number = || std::str::from_utf8(parts.next()?).ok()?.parse::<i64>().ok();
                let (date, size, lines) = (number()?, number()?, number()?);
                let path = OsString::from_vec(parts.next()?.to_vec()).into();
                Some((path, (date, size.unsigned_abs(), lines.unsigned_abs())))
            })
            .collect();
        Self {
            known: Mutex::new(Known {
                lines,
                changed: false,
            }),
        }
    }

    pub fn save(&self, home: &Path) {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if !std::mem::take(&mut known.changed) {
            return;
        }
        let mut text = Vec::new();
        for (path, (date, size, lines)) in &known.lines {
            text.extend_from_slice(format!("{date} {size} {lines} ").as_bytes());
            text.extend_from_slice(path.as_os_str().as_bytes());
            text.push(0);
        }
        let _ = disk::replace(&Self::file(home), &text);
    }

    /// The lines of a file, if they are known.
    fn get(&self, path: &Path, date: i64, size: u64) -> Option<u64> {
        let known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        let found = known.lines.get(path)?;
        ((found.0, found.1) == (date, size)).then_some(found.2)
    }

    pub fn known(&self, path: &Path, meta: &Metadata) -> Option<u64> {
        self.get(path, meta.mtime(), meta.size())
    }

    /// The lines of a file; it is read if it has to be.
    pub fn lines(&self, path: &Path, meta: &Metadata) -> u64 {
        if let Some(lines) = self.get(path, meta.mtime(), meta.size()) {
            return lines;
        }
        let lines = count_lines(path).unwrap_or(0);
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        known
            .lines
            .insert(path.to_owned(), (meta.mtime(), meta.size(), lines));
        known.changed = true;
        lines
    }
}

fn count_lines(path: &Path) -> std::io::Result<u64> {
    let mut file = std::fs::File::open(path)?;
    let mut chunk = vec![0u8; 256 * 1024];
    let mut lines = 0;
    let mut last = b'\n';
    loop {
        match file.read(&mut chunk)? {
            0 => break,
            read => {
                lines += memchr::memchr_iter(b'\n', &chunk[..read]).count() as u64;
                last = chunk[read - 1];
            }
        }
    }
    // The last one may not have its end.
    Ok(lines + u64::from(last != b'\n'))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    path: PathBuf,
    /// As it is seen.
    text: String,
    /// What it is for, the main thing first: places in `purposes()`.
    purposes: Vec<usize>,
    /// Its place among the good ones for its purpose; the rest go after.
    order: usize,
    date: i64,
    size: u64,
}

pub struct Wordlists {
    home: PathBuf,
    folders: Vec<PathBuf>,
    uses: Vec<Visit>,
    entries: RwLock<Arc<Vec<Entry>>>,
    list: Mutex<Arc<List>>,
    filter: Mutex<Option<usize>>,
    pub counts: Arc<Counts>,
    ready: std::sync::atomic::AtomicBool,
}

/// The place of a purpose by its name (`dirs`).
pub fn purpose(name: &str) -> Option<usize> {
    purposes().iter().position(|p| p.name == name)
}

fn purpose_text(at: usize) -> &'static str {
    let text = purposes().get(at).map_or("", |p| p.text.get(words::lang()));
    // "Palabras (sirven para rutas y archivos)": the rest does not fit.
    text.split([' ', ','])
        .next()
        .filter(|_| text.contains(['(', ',']))
        .unwrap_or(text)
}

impl Wordlists {
    pub fn new(home: &Path, folders: &[String], filter: Option<&str>) -> Self {
        Self {
            home: home.to_owned(),
            folders: folders.iter().map(|f| expand(home, f)).collect(),
            uses: visits::read(&visits::wordlists(home), words::now()),
            entries: RwLock::default(),
            list: Mutex::default(),
            filter: Mutex::new(filter.and_then(purpose)),
            counts: Arc::new(Counts::load(home)),
            ready: false.into(),
        }
    }

    /// Looks for them; meant for a thread of its own.
    pub fn look(&self) {
        let mut found = Finder {
            home: &self.home,
            entries: Vec::new(),
            seen: HashSet::new(),
        };
        found.known();
        for folder in &self.folders {
            let name = folder
                .file_name()
                .unwrap_or(folder.as_os_str())
                .to_string_lossy();
            found.walk(folder, &name, Kinds::Any);
        }
        let used: HashMap<&Path, usize> = self
            .uses
            .iter()
            .enumerate()
            .map(|(at, u)| (u.path.as_path(), at))
            .collect();
        found.entries.sort_by_key(|e| {
            let main = e.purposes.first().copied().unwrap_or(usize::MAX);
            (
                used.get(e.path.as_path()).copied().unwrap_or(usize::MAX),
                main,
                e.order,
                e.text.clone(),
            )
        });
        *self.entries.write().unwrap_or_else(PoisonError::into_inner) = Arc::new(found.entries);
        self.ready.store(true, std::sync::atomic::Ordering::Release);
        self.fill();
    }

    /// Makes the list of what the filter lets through.
    fn fill(&self) {
        let entries = self
            .entries
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let mut filter = self.filter.lock().unwrap_or_else(PoisonError::into_inner);
        let fits = |entry: &Entry, filter: Option<usize>| {
            filter.is_none_or(|f| entry.purposes.contains(&f))
        };
        // None here for that: better all of them than nothing.
        if !entries.iter().any(|e| fits(e, *filter)) {
            *filter = None;
        }
        // In the order they are: the ones used and the good ones first.
        let list = Arc::new(List::default());
        let mut feed = Feed::new(list.clone(), || {});
        let used: HashSet<&Path> = self.uses.iter().map(|u| u.path.as_path()).collect();
        let mut chosen: Vec<(usize, &Entry)> = entries
            .iter()
            .enumerate()
            .filter(|(_, e)| fits(e, *filter))
            .collect();
        if let Some(filter) = *filter {
            // The good ones for this, in their order, whatever else they are
            // for; the used ones stay on top.
            let good = |e: &Entry| {
                purposes()[filter]
                    .lists
                    .iter()
                    .position(|l| {
                        e.path.ends_with(l.path) || (!l.was.is_empty() && e.path.ends_with(l.was))
                    })
                    .unwrap_or(usize::MAX)
            };
            chosen.sort_by_key(|(at, e)| {
                if used.contains(e.path.as_path()) {
                    (0, *at)
                } else {
                    (1, good(e))
                }
            });
        }
        for (at, entry) in chosen {
            feed.push(&entry.text, &u32::try_from(at).unwrap_or(0).to_ne_bytes());
        }
        drop(feed);
        *self.list.lock().unwrap_or_else(PoisonError::into_inner) = list;
    }

    fn describe(&self) -> Arc<Describe> {
        let entries = self
            .entries
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let counts = self.counts.clone();
        let filter = *self.filter.lock().unwrap_or_else(PoisonError::into_inner);
        Arc::new(move |_, text, data| {
            let at = data.try_into().map_or(0, u32::from_ne_bytes) as usize;
            let Some(entry) = entries.get(at) else {
                return Item::default();
            };
            let lines = match packed(&entry.path) {
                Some(kind) => kind.to_owned(),
                None => counts
                    .get(&entry.path, entry.date, entry.size)
                    .map(count)
                    .unwrap_or_default(),
            };
            let purpose = entry.purposes.first().map_or("", |p| purpose_text(*p));
            let mut notes = vec![lines, size(entry.size)];
            if filter.is_none() {
                notes.push(purpose.to_owned());
            }
            Item {
                value: entry.path.as_os_str().as_bytes().to_vec(),
                name: name_of(&text),
                text,
                notes,
                show: Show::Wordlist(entry.path.clone(), purpose.to_owned()),
                theirs: false,
            }
        })
    }
}

impl Source for Wordlists {
    fn search(
        &self,
        typed: &str,
        last: Option<&Arc<dyn Answer>>,
        stop: &(dyn Fn() -> bool + Sync),
    ) -> Option<Arc<dyn Answer>> {
        let list = self
            .list
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        Listed::search(&list, &self.describe(), typed, last, stop)
    }

    fn busy(&self) -> bool {
        !self.ready.load(std::sync::atomic::Ordering::Acquire)
    }

    fn filter(&self) -> Option<String> {
        let filter = *self.filter.lock().unwrap_or_else(PoisonError::into_inner);
        filter.map(|f| purpose_text(f).to_owned())
    }

    fn unfilter(&self) {
        *self.filter.lock().unwrap_or_else(PoisonError::into_inner) = None;
        self.fill();
    }

    /// Counts the lines of the ones that are being seen.
    fn seen(&self, items: &[Item]) -> bool {
        let mut some = false;
        for item in items {
            let path = Path::new(std::ffi::OsStr::from_bytes(&item.value));
            if packed(path).is_some() || !item.notes.first().is_some_and(String::is_empty) {
                continue;
            }
            if let Ok(meta) = std::fs::metadata(path) {
                self.counts.lines(path, &meta);
                some = true;
            }
        }
        some
    }
}

/// Looks for them in its own thread, and tells when they are there.
pub fn start(lists: &Arc<Wordlists>, desk: &Arc<Desk>) {
    let (lists, desk) = (lists.clone(), desk.clone());
    let _ = std::thread::Builder::new().spawn(move || {
        lists.look();
        desk.news();
    });
}

fn packed(path: &Path) -> Option<&'static str> {
    let end = path.extension()?.to_str()?;
    ["gz", "zip", "7z", "bz2", "xz", "zst"]
        .into_iter()
        .find(|p| *p == end)
}

/// Which files of a folder are lists.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kinds {
    Any,
    /// Only the ones with this end: the folder has other things too.
    Only(&'static [&'static str]),
}

impl Kinds {
    fn fits(self, path: &Path) -> bool {
        let end = path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_ascii_lowercase);
        let end = end.as_deref().unwrap_or("");
        match self {
            Self::Only(ends) => ends.contains(&end),
            Self::Any => {
                const NOT: &[&str] = &[
                    "md", "py", "sh", "rb", "pl", "js", "php", "html", "png", "jpg", "pdf", "yml",
                    "yaml", "json", "toml", "conf", "cfg", "c", "h", "go", "exe", "jsp", "asp",
                    "aspx", "class", "jar", "war", "xml", "cfm", "svg", "gif", "ico", "so", "dll",
                ];
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                let paper = [
                    "LICENSE",
                    "README",
                    "CHANGELOG",
                    "Makefile",
                    "CODEOWNERS",
                    "CONTRIBUTORS",
                ];
                !NOT.contains(&end) && !name.starts_with('.') && !paper.contains(&name)
            }
        }
    }
}

struct Finder<'a> {
    home: &'a Path,
    entries: Vec<Entry>,
    /// The same file can be in several places.
    seen: HashSet<(u64, u64)>,
}

impl Finder<'_> {
    /// The collections, each in the first place where it is.
    fn known(&mut self) {
        let places: HashMap<&str, PathBuf> = roots()
            .iter()
            .filter_map(|root| {
                let mut dirs = root.dirs.iter().map(|d| expand(self.home, d));
                Some((root.id, dirs.find(|d| d.is_dir())?))
            })
            .collect();
        // What each file is for, when somebody said so.
        let mut said: HashMap<PathBuf, (Vec<usize>, usize)> = HashMap::new();
        for (at, purpose) in purposes().iter().enumerate() {
            for (order, list) in purpose.lists.iter().enumerate() {
                let Some(root) = places.get(list.root) else {
                    continue;
                };
                let names = [list.path, list.was].into_iter().filter(|n| !n.is_empty());
                for name in names {
                    said.entry(root.join(name))
                        .or_insert_with(|| (Vec::new(), order))
                        .0
                        .push(at);
                }
            }
        }
        for root in roots() {
            let Some(place) = places.get(root.id) else {
                continue;
            };
            let kinds = match root.id {
                "john" => Kinds::Only(&["lst", "rule"]),
                "hashcat-rules" => Kinds::Only(&["rule"]),
                "hashcat-masks" => Kinds::Only(&["hcmask"]),
                _ => Kinds::Any,
            };
            let first = self.entries.len();
            self.walk(
                place,
                if root.id == "seclists" { "" } else { root.id },
                kinds,
            );
            for entry in &mut self.entries[first..] {
                if let Some((purposes, order)) = said.get(&entry.path) {
                    entry.purposes = purposes.clone();
                    entry.order = *order;
                }
            }
        }
    }

    fn walk(&mut self, root: &Path, label: &str, kinds: Kinds) {
        let mut next = vec![(root.to_owned(), 0)];
        while let Some((folder, depth)) = next.pop() {
            for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
                if self.entries.len() > 50_000 {
                    return;
                }
                let path = entry.path();
                let Ok(kind) = entry.file_type() else {
                    continue;
                };
                if kind.is_dir() {
                    if depth < 8 && !entry.file_name().as_bytes().starts_with(b".") {
                        next.push((path, depth + 1));
                    }
                    continue;
                }
                if !kinds.fits(&path) {
                    continue;
                }
                // A link is followed to a file, not to a folder.
                let Ok(meta) = std::fs::metadata(&path) else {
                    continue;
                };
                if !meta.is_file()
                    || meta.size() == 0
                    || !self.seen.insert((meta.dev(), meta.ino()))
                {
                    continue;
                }
                let inside = path.strip_prefix(root).unwrap_or(&path).to_string_lossy();
                let text = if label.is_empty() {
                    inside.into_owned()
                } else {
                    format!("{label}/{inside}")
                };
                self.entries.push(Entry {
                    purposes: guess(&text).and_then(purpose).into_iter().collect(),
                    order: usize::MAX,
                    date: meta.mtime(),
                    size: meta.size(),
                    text,
                    path,
                });
            }
        }
    }
}

/// What a list is for, by where it is and how it is called. The first that
/// fits is the one.
fn guess(text: &str) -> Option<&'static str> {
    const RULES: &[(&str, &str)] = &[
        (".rule", "rules"),
        (".hcmask", "masks"),
        ("web-content/cms", "cms"),
        ("web-content/api", "api"),
        ("web-content/", "dirs"),
        ("/dns/", "subdomains"),
        ("subdomain", "subdomains"),
        ("vhost", "vhosts"),
        ("snmp", "snmp"),
        ("wifi", "wifi"),
        ("default-cred", "defaults"),
        ("default_userpass", "defaults"),
        ("default_pass", "defaults"),
        ("jwt", "jwt"),
        ("user-agent", "useragents"),
        ("useragent", "useragents"),
        ("usernames/", "users"),
        ("user", "users"),
        ("passw", "passwords"),
        ("passphrase", "passwords"),
        ("rockyou", "passwords"),
        ("contrase", "passwords"),
        ("clave", "passwords"),
        ("/lfi", "lfi"),
        ("traversal", "lfi"),
        ("xss", "xss"),
        ("sqli", "sqli"),
        ("sql", "sqli"),
        ("ldap", "ldap"),
        ("param", "params"),
        ("extension", "extensions"),
        ("infrastructure/", "ports"),
        ("ports", "ports"),
        ("inject", "injection"),
        ("xxe", "injection"),
        ("ssti", "injection"),
        ("dirb", "dirs"),
        ("director", "dirs"),
        ("rutas", "dirs"),
        ("fuzz", "fuzz"),
    ];
    let text = text.to_lowercase();
    RULES
        .iter()
        .find(|(part, _)| text.contains(part))
        .map(|(_, purpose)| *purpose)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_says_what_a_list_is_for() {
        for (text, want) in [
            ("Discovery/Web-Content/raft-large-words.txt", Some("dirs")),
            ("Discovery/Web-Content/CMS/Drupal.txt", Some("cms")),
            ("Discovery/DNS/tlds.txt", Some("subdomains")),
            ("Passwords/WiFi-WPA/top62.txt", Some("wifi")),
            (
                "Passwords/Leaked-Databases/rockyou-75.txt",
                Some("passwords"),
            ),
            ("Usernames/Honeypot.txt", Some("users")),
            ("Fuzzing/LFI/x.txt", Some("lfi")),
            ("hashcat/best64.rule", Some("rules")),
            ("dict/words", None),
        ] {
            assert_eq!(guess(text), want, "{text}");
            assert!(
                want.is_none_or(|w| purpose(w).is_some()),
                "{want:?} is not a purpose"
            );
        }
        for (_, name) in [("", "dirs"), ("", "useragents")] {
            assert!(!purpose_text(purpose(name).unwrap()).is_empty());
        }
    }

    fn texts(lists: &Wordlists, typed: &str) -> Vec<String> {
        let answer = lists.search(typed, None, &|| false).unwrap();
        (0..answer.total())
            .map(|at| answer.item(at).unwrap().text)
            .collect()
    }

    #[test]
    fn they_are_found_grouped_and_filtered() {
        let home = std::env::temp_dir().join(format!("nosh-lists-{}", std::process::id()));
        let put = |name: &str, text: &str| {
            let path = home.join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let _ = std::fs::remove_dir_all(&home);
        put("mias/x-passwords.txt", "a\nb\nc");
        put("mias/README.md", "no");
        put("mias/vacia.txt", "");
        put("mias/subdominios/dns/tel.txt", "www\n");
        put("mias/otra.txt", "x\n");
        std::os::unix::fs::symlink("otra.txt", home.join("mias/liga.txt")).unwrap();
        let used = home.join("mias/otra.txt");
        visits::add(
            &visits::wordlists(&home),
            std::slice::from_ref(&used),
            words::now(),
        )
        .unwrap();

        let lists = Wordlists {
            // Only the ones made here, not the ones of this machine.
            home: home.clone(),
            folders: vec![home.join("mias")],
            uses: visits::read(&visits::wordlists(&home), words::now()),
            entries: RwLock::default(),
            list: Mutex::default(),
            filter: Mutex::new(None),
            counts: Arc::new(Counts::default()),
            ready: false.into(),
        };
        lists.look();
        let mine = |typed: &str| -> Vec<String> {
            texts(&lists, typed)
                .into_iter()
                .filter(|t| t.starts_with("mias/"))
                .collect()
        };
        let all = mine("");
        assert_eq!(all.len(), 3, "{all:?}");
        // The used one first, or the other name of the same file.
        assert!(
            all[0] == "mias/otra.txt" || all.contains(&"mias/liga.txt".to_owned()),
            "{all:?}"
        );
        assert_eq!(mine("'mias pass"), ["mias/x-passwords.txt"]);

        *lists.filter.lock().unwrap() = purpose("subdomains");
        lists.fill();
        assert_eq!(mine(""), ["mias/subdominios/dns/tel.txt"]);
        assert_eq!(lists.filter().as_deref(), Some("Subdominios"));
        lists.unfilter();
        assert_eq!(mine("").len(), 3);

        let answer = lists.search("'mias pass", None, &|| false).unwrap();
        let item = answer.item(0).unwrap();
        assert_eq!(item.notes, ["", "5B", "Contraseñas"]);
        assert!(lists.seen(&[item]));
        assert_eq!(answer.item(0).unwrap().notes, ["3", "5B", "Contraseñas"]);
        lists.counts.save(&home);
        std::fs::remove_dir_all(&home).unwrap();
    }
}
