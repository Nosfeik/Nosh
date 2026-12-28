//! A tree of files goes in, what is found comes out; also after it changes.

use super::format::Tree;
use super::skip::Skip;
use super::{Ask, Index, Plan, Taste, Work, build, search};
use crate::query::Query;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

struct Disk(PathBuf);

impl Disk {
    fn new(name: &str, files: &[&str]) -> Self {
        // What is looked for is looked for in the whole path: a number in the name
        // of this folder would be found too.
        let id = std::process::id().to_string();
        let id: String = id.bytes().map(|d| char::from(b'A' + d - b'0')).collect();
        let root = std::env::temp_dir().join(format!("nosh-index-{name}-{id}"));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let disk = Self(root.canonicalize().unwrap());
        files.iter().for_each(|f| disk.put(f));
        disk.settle();
        disk
    }

    fn put(&self, file: &str) {
        let path = self.0.join(file);
        if file.ends_with('/') {
            std::fs::create_dir_all(path).unwrap();
        } else {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
    }

    /// As if nothing had changed for a while: a folder that changed right now
    /// is always read again.
    fn settle(&self) {
        let old = SystemTime::now() - Duration::from_secs(60);
        let mut next = vec![self.0.clone()];
        while let Some(folder) = next.pop() {
            let handle = std::fs::File::open(&folder).unwrap();
            if handle.metadata().unwrap().modified().unwrap() > old {
                handle.set_modified(old).unwrap();
            }
            for entry in std::fs::read_dir(&folder).unwrap().flatten() {
                if entry.file_type().unwrap().is_dir() {
                    next.push(entry.path());
                }
            }
        }
    }

    fn build(&self, last: Option<&Index>, threads: usize) -> (Tree, Work) {
        let plan = Plan {
            roots: vec![self.0.clone()],
            skip: Skip::new(&self.0, &[]),
            settings: 7,
            threads,
            limit: 0,
        };
        build(&plan, last)
    }

    fn find(&self, index: &Index, typed: &str, folders: bool) -> Vec<String> {
        // Around it nothing is hidden or deep that could change the order.
        let taste = Taste::new(index, &self.0, Path::new("/nowhere"));
        let query = Query::parse(typed);
        let ask = Ask {
            query: &query,
            home: &self.0,
            limit: usize::MAX,
            folders,
            stop: &|| false,
        };
        let hits = search(index, &taste, &ask).unwrap();
        assert_eq!(hits.keys.len(), hits.total, "{typed:?}");
        hits.keys
            .iter()
            .map(|key| {
                let (path, folder) = index.path_at((key & 0xffff_ffff) as usize);
                let path = String::from_utf8(path).unwrap();
                let path = path.strip_prefix(self.0.to_str().unwrap()).unwrap();
                format!("{}{}", &path[1..], if folder { "/" } else { "" })
            })
            .collect()
    }
}

impl Drop for Disk {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const FILES: &[&str] = &[
    "etc/hosts",
    "etc/nmap/nmap.conf",
    "lists/rockyou.txt",
    "lists/rockyou.txt.gz",
    "lists/old-rockyou-75.txt",
    "olmeca/scans/full.nmap",
    "olmeca/scans/Full-UDP.nmap",
    "olmeca/notas.md",
    "tolteca/scans/full.xml",
    "tolteca/Música y más/canción.mp3",
    "empty/",
    ".zshrc",
    "src/zshrc-notes.md",
];

#[test]
fn a_fragment_finds_it() {
    let disk = Disk::new("find", FILES);
    let index = Index::of(disk.build(None, 1).0);
    for (typed, want) in [
        // All of the name, its start, a word of it.
        (
            "rockyou",
            &[
                "lists/rockyou.txt",
                "lists/rockyou.txt.gz",
                "lists/old-rockyou-75.txt",
            ][..],
        ),
        (
            "rockyou.txt",
            &["lists/rockyou.txt", "lists/rockyou.txt.gz"],
        ),
        ("ockyo 75", &["lists/old-rockyou-75.txt"]),
        // Words in the folders, in any order.
        (
            "full olmeca",
            &["olmeca/scans/full.nmap", "olmeca/scans/Full-UDP.nmap"],
        ),
        ("tolt full", &["tolteca/scans/full.xml"]),
        ("full !nmap", &["tolteca/scans/full.xml"]),
        ("full !tolteca !udp", &["olmeca/scans/full.nmap"]),
        // Capitals count when there is one.
        ("Full", &["olmeca/scans/Full-UDP.nmap"]),
        ("FULL", &[]),
        // The start, the end, all.
        (
            "nmap$",
            &[
                "etc/nmap/",
                "olmeca/scans/full.nmap",
                "olmeca/scans/Full-UDP.nmap",
            ],
        ),
        ("^nmap$", &["etc/nmap/"]),
        ("^nmap.", &["etc/nmap/nmap.conf"]),
        // Pieces of a path.
        ("etc/ho", &["etc/hosts"]),
        ("scans/full.x", &["tolteca/scans/full.xml"]),
        ("mp/nmap", &[]),
        ("ap/nmap", &["etc/nmap/nmap.conf"]),
        ("~/etc/n", &["etc/nmap/", "etc/nmap/nmap.conf"]),
        ("etc/ nmap", &["etc/nmap/", "etc/nmap/nmap.conf"]),
        // What a folder has inside, after what has the word in its name.
        ("empty", &["empty/"]),
        ("lists 75", &["lists/old-rockyou-75.txt"]),
        // A name that starts with a dot is that name.
        ("zshrc", &[".zshrc", "src/zshrc-notes.md"]),
        // Written loosely, when there is nothing better.
        (
            "rkyou",
            &[
                "lists/rockyou.txt",
                "lists/rockyou.txt.gz",
                "lists/old-rockyou-75.txt",
            ],
        ),
        ("musica", &["tolteca/Música y más/"]),
        ("cancion", &["tolteca/Música y más/canción.mp3"]),
        ("zzz", &[]),
        ("", &[]),
        // Half written, or with a sign too many.
        ("etc//hosts", &["etc/hosts"]),
        ("etc/nmap//", &["etc/nmap/nmap.conf"]),
        ("/ // ~ hosts !/", &["etc/hosts"]),
        ("^/ hosts$", &["etc/hosts"]),
    ] {
        assert_eq!(disk.find(&index, typed, false), want, "{typed:?}");
    }
    let mut folders = disk.find(&index, "scans", true);
    folders.sort_unstable();
    assert_eq!(folders, ["olmeca/scans/", "tolteca/scans/"]);
    assert_eq!(disk.find(&index, "scans", false)[2..].len(), 3);
}

#[test]
fn what_never_matters_is_not_read() {
    let disk = Disk::new(
        "skip",
        &[
            "p/.git/config",
            "p/node_modules/x/index.js",
            "p/target/debug/p",
            "p/Cargo.toml",
            "eng/target/10.10.10.5",
            "c/CACHEDIR.TAG",
            "c/data",
            ".cache/x",
        ],
    );
    std::os::unix::fs::symlink("/", disk.0.join("all")).unwrap();
    let index = Index::of(disk.build(None, 1).0);
    // The folder itself is there; not what it has.
    assert_eq!(disk.find(&index, ".git", false), ["p/.git/"]);
    assert_eq!(disk.find(&index, "config", false), [""; 0]);
    assert_eq!(disk.find(&index, "index.js", false), [""; 0]);
    assert_eq!(disk.find(&index, "debug", false), [""; 0]);
    assert_eq!(disk.find(&index, "10.10", false), ["eng/target/10.10.10.5"]);
    assert_eq!(disk.find(&index, "^data$", false), [""; 0]);
    assert_eq!(
        disk.find(&index, "^all$", false),
        ["all"],
        "a link is not followed"
    );
}

#[test]
fn only_what_changed_is_read_again() {
    let disk = Disk::new("again", FILES);
    let (tree, work) = disk.build(None, 1);
    assert_eq!((work.folders, work.read), (11, 11));
    let index = Index::of(tree.clone());
    let (same, work) = disk.build(Some(&index), 1);
    assert_eq!((work.folders, work.read), (11, 0));
    assert_eq!(same, tree);

    disk.put("olmeca/scans/web/nuevo.txt");
    std::fs::remove_file(disk.0.join("etc/hosts")).unwrap();
    std::fs::rename(disk.0.join("tolteca"), disk.0.join("maya")).unwrap();
    let (next, work) = disk.build(Some(&index), 1);
    // The top, `scans`, `web`, `etc`, and the two of the one with a new name,
    // that is another for the index, with the one inside it.
    assert_eq!((work.folders, work.read), (12, 7));
    let next = Index::of(next);
    assert_eq!(
        disk.find(&next, "nuevo", false),
        ["olmeca/scans/web/nuevo.txt"]
    );
    assert_eq!(disk.find(&next, "etc/hosts", false), [""; 0]);
    assert_eq!(disk.find(&next, "full.xml", false), ["maya/scans/full.xml"]);
    disk.settle();
    let fresh = Index::of(disk.build(None, 1).0);
    for typed in ["a", "full", "scans", "e t"] {
        assert_eq!(
            disk.find(&next, typed, false),
            disk.find(&fresh, typed, false),
            "{typed}"
        );
    }
}

#[test]
fn it_is_the_same_from_its_file() {
    let disk = Disk::new("file", FILES);
    let (tree, _) = disk.build(None, 1);
    let file = disk.0.join("x/files.idx");
    tree.save(&file).unwrap();
    let mode = std::os::unix::fs::PermissionsExt::mode(&file.metadata().unwrap().permissions());
    assert_eq!(mode & 0o777, 0o600);
    let (made, read) = (Index::of(tree), Index::open(&file).unwrap());
    assert_eq!(made.folders(), read.folders());
    assert_eq!(made.dates(), read.dates());
    assert_eq!((made.entries(), made.settings()), (read.entries(), 7));
    assert_eq!(
        disk.find(&made, "full", false),
        disk.find(&read, "full", false)
    );
    assert_eq!(
        read.find(&disk.0.join("olmeca/scans"))
            .map(|f| read.name(f).to_vec()),
        Some(b"scans".to_vec())
    );
    assert_eq!(read.find(Path::new("/nowhere")), None);

    // Cut, or with a place outside of it: not an index.
    let whole = std::fs::read(&file).unwrap();
    for cut in [0, 10, 48, whole.len() - 1] {
        std::fs::write(&file, &whole[..cut]).unwrap();
        assert!(Index::open(&file).is_err(), "{cut}");
    }
    let mut wrong = whole;
    wrong[48 + 16 + 8..48 + 16 + 12].fill(0xff);
    std::fs::write(&file, &wrong).unwrap();
    assert!(Index::open(&file).is_err());
}

#[test]
fn many_files_and_many_threads_find_the_same_as_looking_one_by_one() {
    let disk = Disk::new("many", &[]);
    let parts = [
        "scan", "Web", "a", "nmap", "x-y", "10.10", "loot", "b.txt", "SCAN2",
    ];
    let mut paths = Vec::new();
    for a in 0..parts.len() {
        for b in 0..parts.len() {
            for c in 0..parts.len() {
                paths.push(format!(
                    "{}{}/{}/{}{}",
                    parts[a],
                    b % 3,
                    parts[b],
                    parts[c],
                    a + b
                ));
            }
        }
    }
    paths.iter().for_each(|p| disk.put(p));
    let (one, many) = (disk.build(None, 1).0, disk.build(None, 6).0);
    let (one, many) = (Index::of(one), Index::of(many));
    let mut all: Vec<String> = Vec::new();
    for path in &paths {
        let mut at = String::new();
        let parts: Vec<&str> = path.split('/').collect();
        for (place, part) in parts.iter().enumerate() {
            at.push_str(part);
            if place + 1 < parts.len() {
                at.push('/');
            }
            all.push(at.clone());
        }
    }
    all.sort_unstable();
    all.dedup();
    assert_eq!(one.entries(), all.len());
    for typed in [
        "scan",
        "a",
        "web a",
        "nmap 1",
        "10.10 loot !b",
        "y x",
        "Web SCAN",
        "t1 .txt",
        "scan !scan2 nm",
        "'web' 0",
    ] {
        let query = Query::parse(typed);
        let mut want: Vec<&String> = all
            .iter()
            .filter(|path| {
                query.terms.iter().all(|term| {
                    let word: String = term.text.iter().collect();
                    // Where it all is, is part of the path too.
                    let path = format!("{}/{path}", disk.0.display());
                    let has = path.split('/').any(|part| {
                        if term.case {
                            part.contains(&word)
                        } else {
                            part.to_lowercase().contains(&word)
                        }
                    });
                    has != term.negated
                })
            })
            .collect();
        want.sort_unstable();
        for index in [&one, &many] {
            let mut found = disk.find(index, typed, false);
            found.sort_unstable();
            assert_eq!(found.iter().collect::<Vec<_>>(), want, "{typed:?}");
        }
    }
}

/// `NOSH_INDEX=~/.cache/nosh/files-x.idx cargo test --release -p nosh-pick how_long -- --ignored --nocapture`
#[test]
#[ignore = "only to measure, with a real index"]
fn how_long_a_search_takes() {
    let index = Index::open(Path::new(&std::env::var("NOSH_INDEX").unwrap())).unwrap();
    let home = PathBuf::from(std::env::var("HOME").unwrap());
    let start = std::time::Instant::now();
    let taste = Taste::new(&index, &home, &home.join("Dev"));
    println!("{} entries; taste {:?}", index.entries(), start.elapsed());
    for typed in [
        "e",
        "r",
        "ro",
        "roc",
        "rock",
        "rockyou",
        "no li",
        "nosh lib rs",
        "etc/hosts",
        "rkyou",
        "a !b",
        "zzzzqq",
        ".rs$",
    ] {
        let query = Query::parse(typed);
        let ask = Ask {
            query: &query,
            home: &home,
            limit: 2000,
            folders: false,
            stop: &|| false,
        };
        let mut times = Vec::new();
        let mut total = 0;
        for _ in 0..15 {
            let start = std::time::Instant::now();
            total = search(&index, &taste, &ask).unwrap().total;
            times.push(start.elapsed());
        }
        times.sort_unstable();
        println!(
            "{typed:12} {total:8} found  {:?} to {:?}",
            times[7], times[14]
        );
    }
}

#[test]
fn anything_can_be_typed() {
    let disk = Disk::new("any", FILES);
    let index = Index::of(disk.build(None, 1).0);
    let signs: Vec<char> = "/~^$!'\\ aBñsn.-日".chars().collect();
    let mut seed = 11u32;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        (seed >> 16) as usize % n
    };
    for _ in 0..20_000 {
        let typed: String = (0..next(9)).map(|_| signs[next(signs.len())]).collect();
        let query = Query::parse(&typed);
        let found = disk.find(&index, &typed, next(2) == 0);
        for path in found
            .iter()
            .take(3)
            .map(String::as_str)
            .chain(["", "/", "~/ñ/a b"])
        {
            let marks = super::search::marks(&query, &disk.0, path);
            let size = path.chars().count();
            assert!(marks.iter().all(|m| *m < size), "{typed:?} in {path:?}");
            super::search::fits(&query, &disk.0, path.as_bytes());
            let mut marks = Vec::new();
            let mut room = crate::fuzzy::Room::default();
            crate::fuzzy::score(&query, path, &mut room, Some(&mut marks));
            assert!(marks.iter().all(|m| *m < size), "{typed:?} in {path:?}");
        }
    }
}
