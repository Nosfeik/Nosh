//! Looks for fragments of names and paths in the index, all of it at each key.
//!
//! The names are one long text, so a word is looked for in all of them at
//! once, and only where it appears is it asked which file that is. What the
//! folders of a path have to say is worked out once per folder.
//!
//! Every word typed has to be somewhere in the path. One in the name of the
//! file is worth more than one in its folders.

use super::format::{Index, NO_PARENT, until_end};
use crate::fuzzy::{self, Room};
use crate::list::in_threads;
use crate::query::{How, Query, Term};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// Letters of names, from the most common to the least: the rare ones of a
/// word are the ones to look for.
const COMMON: &[u8] = b"e./-_stainorcl0md1pu2hg3b4f58976yvkxwjzq";

/// A piece of text to be found, in small letters unless `case`.
#[derive(Debug, Clone)]
struct Fragment {
    text: Vec<u8>,
    case: bool,
    /// Its two least common letters.
    rare: (usize, usize),
}

impl Fragment {
    fn new(text: Vec<u8>, case: bool) -> Self {
        let rank = |at: usize| {
            let b = text[at].to_ascii_lowercase();
            COMMON.iter().position(|c| *c == b).unwrap_or(COMMON.len())
        };
        let first = (0..text.len()).max_by_key(|at| rank(*at)).unwrap_or(0);
        let second = (0..text.len())
            .filter(|at| *at != first)
            .max_by_key(|at| rank(*at))
            .unwrap_or(first);
        Self {
            rare: (first, second),
            text,
            case,
        }
    }

    fn at(&self, text: &[u8], at: usize) -> bool {
        text.get(at..at + self.text.len())
            .is_some_and(|part| self.is(part))
    }

    fn is(&self, part: &[u8]) -> bool {
        if self.case {
            part == self.text
        } else {
            part.eq_ignore_ascii_case(&self.text)
        }
    }

    /// The first place from `from` on where it is.
    fn find(&self, text: &[u8], from: usize) -> Option<usize> {
        const WIDE: usize = 32;
        let size = self.text.len();
        let last = text.len().checked_sub(size)?;
        // With this bit on, a capital letter is a small one. Only for letters.
        let bit = |b: u8| {
            if !self.case && b.is_ascii_alphabetic() {
                0x20
            } else {
                0
            }
        };
        let (one, two) = (self.text[self.rare.0], self.text[self.rare.1]);
        let (bit_one, bit_two) = (bit(one), bit(two));
        let mut at = from;
        while at + WIDE <= last + 1 {
            let left = &text[at + self.rare.0..][..WIDE];
            let right = &text[at + self.rare.1..][..WIDE];
            // Written so that the compiler does the 32 at once.
            let mut any = 0u8;
            for (l, r) in left.iter().zip(right) {
                any |= u8::from((l | bit_one) == one) & u8::from((r | bit_two) == two);
            }
            if any != 0 {
                let place = (at..at + WIDE).find(|at| self.at(text, *at));
                if place.is_some() {
                    return place;
                }
            }
            at += WIDE;
        }
        (at..=last).find(|at| self.at(text, *at))
    }
}

/// A word, as it is looked for in paths.
#[derive(Debug, Clone)]
struct Word {
    /// `etc/nmap` has two parts: a folder that ends in `etc`, and in it a name
    /// that starts with `nmap`.
    parts: Vec<Fragment>,
    /// At the very start of the name, or of the path if it has a `/`.
    start: bool,
    end: bool,
    /// It ended in `/`: only what is inside of that folder.
    inside: bool,
    negated: bool,
}

impl Word {
    fn new(term: &Term, home: &Path) -> Option<Self> {
        let mut text: String = term.text.iter().collect();
        let mut start = matches!(term.how, How::Start | How::Whole);
        if text == "~" || text.starts_with("~/") {
            text.replace_range(..1, &home.to_string_lossy());
            start = true;
        }
        let inside = text.ends_with('/');
        let text = text.trim_end_matches('/');
        // A `/` alone is in every path: it is still being written.
        if text.is_empty() {
            return None;
        }
        // Only the first part can be empty: `/etc`, but not `a//b`.
        let parts: Vec<Fragment> = text
            .split('/')
            .enumerate()
            .filter(|(at, part)| *at == 0 || !part.is_empty())
            .map(|(_, part)| Fragment::new(part.as_bytes().to_vec(), term.case))
            .collect();
        Some(Self {
            end: inside || matches!(term.how, How::End | How::Whole),
            parts,
            start,
            inside,
            negated: term.negated,
        })
    }

    /// The part that has to be in the name.
    fn last(&self) -> &Fragment {
        &self.parts[self.parts.len() - 1]
    }

    /// How good a name is for this word, or `None`. `folder` is where it is.
    fn worth(&self, index: &Index, folder: Option<usize>, name: &[u8]) -> Option<i32> {
        let last = self.last();
        let size = last.text.len();
        if self.parts.len() > 1 {
            let fits = if self.end {
                last.is(name)
            } else {
                last.at(name, 0)
            };
            if !fits || !self.above(index, folder) {
                return None;
            }
            return Some(if size == name.len() { 100 } else { 75 });
        }
        if size > name.len() {
            return None;
        }
        let at = match (self.start, self.end) {
            (true, true) => last.is(name).then_some(0)?,
            (true, false) => last.at(name, 0).then_some(0)?,
            (false, true) => last
                .at(name, name.len() - size)
                .then_some(name.len() - size)?,
            (false, false) => {
                // The first place where a word starts, or just the first.
                let first = last.find(name, 0)?;
                let mut at = first;
                loop {
                    // Of a single letter there are too many to be choosy.
                    if size == 1 || starts_word(name, at) {
                        break at;
                    }
                    match last.find(name, at + 1) {
                        Some(next) => at = next,
                        None => break first,
                    }
                }
            }
        };
        let rest = &name[at + size..];
        // `zshrc` is all of `.zshrc`.
        let at = if at == 1 && name[0] == b'.' { 0 } else { at };
        let quality = match at {
            0 if rest.is_empty() => 100,
            0 if rest[0] == b'.' && !rest[1..].contains(&b'.') => 92,
            0 => 75,
            at if starts_word(name, at) => 60,
            _ => 35,
        };
        let cover = 20 * size / name.len().max(1);
        Some(quality + i32::try_from(cover).unwrap_or(0))
    }

    /// Whether the folders above a name are those of the word.
    fn above(&self, index: &Index, folder: Option<usize>) -> bool {
        let mut names = Above {
            index,
            folder,
            rest: &[],
        };
        let above = &self.parts[..self.parts.len() - 1];
        for (at, part) in above.iter().enumerate().rev() {
            // `/etc`: before the first `/` there is nothing to look at, but
            // with `^` there has to be nothing at all.
            if at == 0 && part.text.is_empty() {
                return !self.start || names.next().is_none();
            }
            let Some(name) = names.next() else {
                return false;
            };
            let fits = if at == 0 && !self.start {
                name.len() >= part.text.len() && part.is(&name[name.len() - part.text.len()..])
            } else {
                part.is(name)
            };
            if !fits {
                return false;
            }
        }
        true
    }
}

fn starts_word(name: &[u8], at: usize) -> bool {
    let Some(before) = at.checked_sub(1).map(|b| name[b]) else {
        return true;
    };
    let c = name[at];
    !before.is_ascii_alphanumeric() && before.is_ascii()
        || before.is_ascii_lowercase() && c.is_ascii_uppercase()
        || !before.is_ascii_digit() && c.is_ascii_digit()
}

/// The names of the folders from one up.
struct Above<'a> {
    index: &'a Index,
    folder: Option<usize>,
    /// What is left of the path of a root.
    rest: &'a [u8],
}

impl<'a> Iterator for Above<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        loop {
            if !self.rest.is_empty() {
                let cut = memchr::memrchr(b'/', self.rest);
                let name = &self.rest[cut.map_or(0, |c| c + 1)..];
                self.rest = &self.rest[..cut.unwrap_or(0)];
                if name.is_empty() {
                    continue;
                }
                return Some(name);
            }
            let folder = self.folder?;
            let name = self.index.name(folder);
            match self.index.folders()[folder].parent {
                NO_PARENT => {
                    self.folder = None;
                    self.rest = name;
                }
                parent => {
                    self.folder = Some(parent as usize);
                    return Some(name);
                }
            }
        }
    }
}

/// Which places matter more, known before anything is typed.
pub struct Taste {
    /// For each folder.
    bonus: Vec<i8>,
}

impl Taste {
    pub fn new(index: &Index, home: &Path, cwd: &Path) -> Self {
        let folders = index.folders();
        let mut bonus = Vec::with_capacity(folders.len());
        let mut depth: Vec<u8> = Vec::with_capacity(folders.len());
        let mut hidden: Vec<bool> = Vec::with_capacity(folders.len());
        for (at, folder) in folders.iter().enumerate() {
            let (deep, hid) = match folder.parent {
                NO_PARENT => {
                    // A root can be deep already.
                    let parts = index
                        .name(at)
                        .split(|b| *b == b'/')
                        .filter(|p| !p.is_empty());
                    let hid = parts.clone().any(|p| p[0] == b'.');
                    (u8::try_from(parts.count()).unwrap_or(u8::MAX), hid)
                }
                parent => {
                    let parent = parent as usize;
                    let name = index.name(at);
                    let hid =
                        hidden[parent] || name.first() == Some(&b'.') || name == b"site-packages";
                    (depth[parent].saturating_add(1), hid)
                }
            };
            depth.push(deep);
            hidden.push(hid);
            bonus.push(-2 * (deep.min(20) as i8) - if hid { 15 } else { 0 });
        }
        let mut taste = Self { bonus };
        for place in [
            "/usr/lib",
            "/usr/share",
            "/usr/include",
            "/usr/src",
            "/var/lib",
            "/opt",
        ] {
            taste.add(index, Path::new(place), -10);
        }
        taste.add(index, home, 10);
        if cwd != Path::new("/") && cwd != home {
            taste.add(index, cwd, 25);
        }
        taste
    }

    fn add(&mut self, index: &Index, place: &Path, points: i8) {
        use std::os::unix::ffi::OsStrExt;
        let mut add = |folder: usize| {
            for bonus in &mut self.bonus[folder..index.end(folder)] {
                *bonus = bonus.saturating_add(points);
            }
        };
        match index.find(place) {
            Some(folder) => add(folder),
            // Or a root is inside of it.
            None => {
                let folders = index.folders().iter().enumerate();
                for (at, _) in folders.filter(|(_, f)| f.parent == NO_PARENT) {
                    if Path::new(std::ffi::OsStr::from_bytes(index.name(at))).starts_with(place) {
                        add(at);
                    }
                }
            }
        }
    }
}

#[derive(Debug, Default)]
pub struct Hits {
    /// Points, length and place, the best the lowest; the place is in `names`.
    pub keys: Vec<u64>,
    /// How many there are, though only the best were asked for.
    pub total: usize,
}

fn key(points: i32, length: usize, place: usize) -> u64 {
    let points = (0x7fff - points).clamp(0, 0xffff) as u64;
    points << 48 | (length.min(0xffff) as u64) << 32 | place as u64
}

pub struct Ask<'a> {
    pub query: &'a Query,
    pub home: &'a Path,
    /// So many of the best.
    pub limit: usize,
    /// Only folders.
    pub folders: bool,
    pub stop: &'a (dyn Fn() -> bool + Sync),
}

struct Search<'a> {
    ask: &'a Ask<'a>,
    index: &'a Index,
    taste: &'a Taste,
    words: Vec<Word>,
    /// For each folder, a bit per word that its path already has.
    has: Vec<u16>,
    all: u16,
    not: u16,
}

/// `None` if it was told to stop.
pub fn search(index: &Index, taste: &Taste, ask: &Ask<'_>) -> Option<Hits> {
    let terms = ask.query.terms.iter().take(16);
    let words: Vec<Word> = terms.filter_map(|t| Word::new(t, ask.home)).collect();
    if words.is_empty() {
        return Some(Hits::default());
    }
    let bits = |negated: bool| {
        let of = words
            .iter()
            .enumerate()
            .filter(|(_, w)| w.negated == negated);
        of.fold(0u16, |all, (at, _)| all | 1 << at)
    };
    let mut search = Search {
        ask,
        index,
        taste,
        all: bits(false),
        not: bits(true),
        words,
        has: Vec::new(),
    };
    search.has = search.folders()?;
    let mut hits = search.names()?;
    search.inside(&mut hits)?;
    // Nothing: maybe it is written loosely, `rkyou` for `rockyou`.
    if hits.total == 0
        && ask
            .query
            .terms
            .iter()
            .any(|t| !t.negated && t.how == How::Loose && t.text.len() > 2)
    {
        search.loosely(&mut hits)?;
    }
    if (ask.stop)() {
        return None;
    }
    hits.keys.sort_unstable();
    hits.keys.truncate(ask.limit);
    Some(hits)
}

/// How much of the work one thread takes at a time.
const FOLDERS: usize = 2048;

impl Search<'_> {
    /// Runs something over all the folders, some at a time, in several
    /// threads. `None` if it was told to stop.
    fn over<T: Send>(&self, work: impl Fn(std::ops::Range<usize>) -> T + Sync) -> Option<Vec<T>> {
        let count = self.index.folders().len();
        let next = AtomicUsize::new(0);
        let halt = AtomicBool::new(false);
        let mut parts = in_threads(count.div_ceil(FOLDERS), || {
            let mut mine = Vec::new();
            loop {
                let turn = next.fetch_add(1, Ordering::Relaxed);
                let from = turn * FOLDERS;
                if from >= count {
                    return mine;
                }
                if halt.load(Ordering::Relaxed) || (self.ask.stop)() {
                    halt.store(true, Ordering::Relaxed);
                    return mine;
                }
                mine.push((turn, work(from..(from + FOLDERS).min(count))));
            }
        });
        if halt.load(Ordering::Relaxed) {
            return None;
        }
        parts.sort_unstable_by_key(|p| p.0);
        Some(parts.into_iter().map(|p| p.1).collect())
    }

    /// The words each folder has in its path, its own name included.
    fn folders(&self) -> Option<Vec<u16>> {
        let folders = self.index.folders();
        let own = self.over(|range| {
            let mut own = Vec::with_capacity(range.len());
            for at in range {
                let parent = folders[at].parent;
                let mut has = 0;
                // What ends in the word is the folder, not what it has inside.
                let words = self.words.iter().enumerate();
                for (bit, word) in words.filter(|(_, w)| !w.end || w.inside) {
                    let found = if parent == NO_PARENT {
                        self.root(word, at)
                    } else {
                        word.worth(self.index, Some(parent as usize), self.index.name(at))
                            .is_some()
                    };
                    if found {
                        has |= 1 << bit;
                    }
                }
                own.push(has);
            }
            own
        })?;
        let mut has: Vec<u16> = own.into_iter().flatten().collect();
        for at in 0..has.len() {
            let parent = folders[at].parent;
            if parent != NO_PARENT {
                has[at] |= has[parent as usize];
            }
        }
        Some(has)
    }

    /// A root is a path of its own: whether the word is in any part of it.
    fn root(&self, word: &Word, at: usize) -> bool {
        let path = self.index.name(at);
        let parts: Vec<&[u8]> = path
            .split(|b| *b == b'/')
            .filter(|p| !p.is_empty())
            .collect();
        if word.parts.len() == 1 {
            return parts
                .iter()
                .any(|p| word.worth(self.index, None, p).is_some());
        }
        // `^/home/x` with the index starting at `/home/x`.
        let typed: Vec<u8> = word
            .parts
            .iter()
            .map(|p| p.text.clone())
            .collect::<Vec<_>>()
            .join(&b'/');
        let whole = Fragment::new(typed, word.parts[0].case);
        if word.start {
            whole.at(path, 0) && path.get(whole.text.len()).is_none_or(|b| *b == b'/')
        } else {
            whole.find(path, 0).is_some()
        }
    }

    /// The names that have a word that their folders do not have.
    fn names(&self) -> Option<Hits> {
        let folders = self.index.folders();
        let names = self.index.names();
        let limit = self.ask.limit;
        let last_word = self.words.iter().rposition(|w| !w.negated && !w.inside);
        let parts = self.over(|range| {
            let mut best = Best::new(limit);
            let mut at = range.start;
            while at < range.end {
                // The word to look for in this folder and the ones after it
                // that lack the same.
                let word = self.wanted(at, last_word);
                let start = at;
                while at < range.end && self.wanted(at, last_word) == word {
                    at += 1;
                }
                let Some(word) = word else { continue };
                let text = &names[..self.index.block(at - 1).end];
                let mut place = folders[start].start as usize;
                let mut folder = start;
                let fragment = self.words[word].last();
                while let Some(found) = fragment.find(text, place) {
                    let begin = memchr::memrchr2(0, b'/', &text[..found]).map_or(0, |b| b + 1);
                    let name = until_end(&text[begin..], false);
                    let end = begin + name.len();
                    place = end + 1;
                    let kind = text[end] == b'/';
                    if self.ask.folders && !kind {
                        continue;
                    }
                    while folder + 1 < at && folders[folder + 1].start as usize <= begin {
                        folder += 1;
                    }
                    if let Some(points) = self.points(folder, name, word) {
                        // Those inside of a folder that has it all are
                        // counted with the rest of it.
                        let counted = self.has[folder] & self.all == self.all;
                        best.add(key(points, name.len(), begin), !counted);
                    }
                }
            }
            best
        })?;
        let mut hits = Hits::default();
        for part in parts {
            hits.total += part.total;
            hits.keys.extend(part.keys);
        }
        Some(hits)
    }

    /// The word that has to be in the names of a folder: the first one that
    /// its path does not have, or the last one typed. `None` if nothing in it
    /// can match.
    fn wanted(&self, folder: usize, last: Option<usize>) -> Option<usize> {
        let has = self.has[folder];
        if has & self.not != 0 {
            return None;
        }
        let lacks = self.all & !has;
        if lacks == 0 {
            return last;
        }
        let inside = self.words.iter().enumerate();
        let hopeless = inside.fold(0u16, |all, (at, w)| all | u16::from(w.inside) << at);
        if lacks & hopeless != 0 {
            return None;
        }
        // The longest is the one in the fewest names.
        (0..self.words.len())
            .filter(|at| lacks >> at & 1 == 1)
            .max_by_key(|at| self.words[*at].last().text.len())
    }

    /// What a name in a folder is worth. `looked` is the word it was found by.
    fn points(&self, folder: usize, name: &[u8], looked: usize) -> Option<i32> {
        let has = self.has[folder];
        let mut points = i32::from(self.taste.bonus[folder]);
        for (at, word) in self.words.iter().enumerate() {
            let above = has >> at & 1 == 1;
            // In the folders is enough, but in the name is better.
            let ask = !word.inside && (!above || at == looked || word.parts.len() == 1);
            let worth = ask
                .then(|| word.worth(self.index, Some(folder), name))
                .flatten();
            match (word.negated, worth) {
                (true, Some(_)) => return None,
                (true, None) => {}
                (false, Some(worth)) => points += worth,
                (false, None) if above && at != looked => points += 15,
                (false, None) => return None,
            }
        }
        Some(points)
    }

    /// The folders whose path has all the words: everything in them matches.
    fn whole(&self, folder: usize) -> bool {
        let has = self.has[folder];
        has & self.all == self.all && has & self.not == 0
    }

    /// Each entry of a folder that can be found: its place and its name.
    fn entries(&self, folder: usize, mut each: impl FnMut(usize, &[u8])) {
        let block = self.index.block(folder);
        let text = &self.index.names()[block.clone()];
        let mut start = 0;
        for end in memchr::memchr2_iter(0, b'/', text) {
            let (at, name) = (start, &text[start..end]);
            start = end + 1;
            if self.ask.folders && text[end] == 0 {
                continue;
            }
            let mut unwanted = self.words.iter().filter(|w| w.negated);
            if !unwanted.any(|w| w.worth(self.index, Some(folder), name).is_some()) {
                each(block.start + at, name);
            }
        }
    }

    /// What is in the folders whose path has all the words. They go after the
    /// ones with a word in their name, and only as many as are needed.
    fn inside(&self, hits: &mut Hits) -> Option<()> {
        let folders = self.index.folders();
        let counts = self.over(|range| {
            let mut count = 0;
            for folder in range.filter(|f| self.whole(*f)) {
                if self.not != 0 {
                    self.entries(folder, |_, _| count += 1);
                } else if self.ask.folders {
                    let text = &self.index.names()[self.index.block(folder)];
                    count += memchr::memchr_iter(b'/', text).count();
                } else {
                    count += folders[folder].count as usize;
                }
            }
            count
        })?;
        hits.total += counts.into_iter().sum::<usize>();
        if hits.keys.len() >= self.ask.limit {
            return Some(());
        }
        let mut whole: Vec<(i32, usize)> = (0..folders.len())
            .filter(|f| self.whole(*f))
            .map(|f| (-i32::from(self.taste.bonus[f]), f))
            .collect();
        whole.sort_unstable();
        let last = self.words.iter().rposition(|w| !w.negated && !w.inside);
        let words = i32::try_from(self.all.count_ones()).unwrap_or(1);
        for (bonus, folder) in whole {
            if hits.keys.len() >= self.ask.limit {
                break;
            }
            self.entries(folder, |place, name| {
                // The ones with the last word in their name are there already.
                let known = last.map(|w| &self.words[w]);
                if known.is_none_or(|w| w.worth(self.index, Some(folder), name).is_none()) {
                    hits.keys.push(key(15 * words - bonus, name.len(), place));
                }
            });
        }
        Some(())
    }

    /// The names that have the letters of the words in their order.
    fn loosely(&self, hits: &mut Hits) -> Option<()> {
        let names = self.index.names();
        let mut known: Vec<u32> = hits.keys.iter().map(|k| (k & 0xffff_ffff) as u32).collect();
        known.sort_unstable();
        let terms: Vec<Query> = self
            .ask
            .query
            .terms
            .iter()
            .filter(|t| !t.negated)
            .map(|t| Query {
                terms: vec![t.clone()],
            })
            .collect();
        if terms.len() != self.all.count_ones() as usize {
            return Some(());
        }
        let bits: Vec<usize> = (0..self.words.len())
            .filter(|at| self.all >> at & 1 == 1)
            .collect();
        let first: Vec<Option<char>> = terms
            .iter()
            .map(|t| t.terms[0].text.first().copied())
            .collect();
        let parts = self.over(|range| {
            let mut best = Best::new(self.ask.limit);
            let mut room = Room::default();
            let mut marks = Vec::new();
            for folder in range {
                let has = self.has[folder];
                if has & self.not != 0 || has & self.all == self.all {
                    continue;
                }
                let block = self.index.block(folder);
                let text = &names[block.clone()];
                let mut start = 0;
                for end in memchr::memchr2_iter(0, b'/', text) {
                    let (at, name) = (start, &text[start..end]);
                    start = end + 1;
                    if self.ask.folders && text[end] == 0 {
                        continue;
                    }
                    let mut points = i32::from(self.taste.bonus[folder]);
                    let fits = terms
                        .iter()
                        .zip(&bits)
                        .zip(&first)
                        .all(|((term, bit), first)| {
                            if has >> bit & 1 == 1 {
                                points += 15;
                                return true;
                            }
                            // Nearly all of them end here.
                            let could = first.is_none_or(|c| {
                                !c.is_ascii()
                                    || name.iter().any(|b| {
                                        b.eq_ignore_ascii_case(&(c as u8)) || !b.is_ascii()
                                    })
                            });
                            let Some(name) =
                                could.then(|| std::str::from_utf8(name).ok()).flatten()
                            else {
                                return false;
                            };
                            let size = term.terms[0].text.len();
                            marks.clear();
                            let Some(found) = fuzzy::score(term, name, &mut room, Some(&mut marks))
                            else {
                                return false;
                            };
                            // Letters scattered all over are not a match.
                            let last = marks.iter().max().copied().unwrap_or(0);
                            let wide = last + 1 - marks.iter().min().copied().unwrap_or(0);
                            points += found / i32::try_from(size).unwrap_or(1) - 20;
                            wide <= size + size / 2 + 1
                        });
                    let place = block.start + at;
                    let unwanted = || {
                        let mut words = self.words.iter().filter(|w| w.negated);
                        words.any(|w| w.worth(self.index, Some(folder), name).is_some())
                    };
                    let new = |place: usize| {
                        known
                            .binary_search(&u32::try_from(place).unwrap_or(0))
                            .is_err()
                    };
                    if fits && new(place) && !unwanted() {
                        best.add(key(points - 200, name.len(), place), true);
                    }
                }
            }
            best
        })?;
        for part in parts {
            hits.total += part.total;
            hits.keys.extend(part.keys);
        }
        Some(())
    }
}

/// The best of many, without keeping them all.
struct Best {
    keys: Vec<u64>,
    limit: usize,
    total: usize,
    /// Nothing worse than this gets in.
    worst: u64,
}

impl Best {
    fn new(limit: usize) -> Self {
        Self {
            keys: Vec::new(),
            limit,
            total: 0,
            worst: u64::MAX,
        }
    }

    fn add(&mut self, key: u64, count: bool) {
        self.total += usize::from(count);
        if key >= self.worst {
            return;
        }
        self.keys.push(key);
        if self.keys.len() >= self.limit.saturating_mul(2) {
            self.keys.select_nth_unstable(self.limit);
            self.keys.truncate(self.limit);
            self.worst = self.keys.iter().max().copied().unwrap_or(u64::MAX);
        }
    }
}

/// Where the words typed are in a path, in characters, to be marked.
pub fn marks(query: &Query, home: &Path, path: &str) -> Vec<usize> {
    let mut marks = Vec::new();
    let bytes = path.as_bytes();
    let name =
        memchr::memrchr(b'/', bytes.strip_suffix(b"/").unwrap_or(bytes)).map_or(0, |at| at + 1);
    let mut add = |from: usize, to: usize| {
        let before = path.get(..from).map_or(0, |t| t.chars().count());
        let size = path.get(from..to).map_or(0, |t| t.chars().count());
        marks.extend(before..before + size);
    };
    for term in query.terms.iter().filter(|t| !t.negated) {
        // `~/x` is written the same way in what is seen.
        let seen = path.starts_with("~/") && term.text.starts_with(&['~']);
        let home = if seen { Path::new("~") } else { home };
        let Some(word) = Word::new(term, home) else {
            continue;
        };
        let typed: Vec<u8> = word
            .parts
            .iter()
            .map(|p| p.text.clone())
            .collect::<Vec<_>>()
            .join(&b'/');
        let whole = Fragment::new(typed, term.case);
        let size = whole.text.len();
        // In the name if it is there, where it is best placed.
        let mut places = Vec::new();
        let mut from = 0;
        while let Some(at) = whole.find(bytes, from) {
            let good = at >= name || word.parts.len() > 1;
            places.push((good, at == 0 || starts_word(bytes, at), at));
            from = at + 1;
        }
        if let Some((.., at)) = places
            .into_iter()
            .max_by_key(|(good, start, at)| (*good, *start, std::cmp::Reverse(*at)))
        {
            add(at, at + size);
        } else if let Some(text) = path.get(name..) {
            // Written loosely.
            let one = Query {
                terms: vec![term.clone()],
            };
            let mut loose = Vec::new();
            fuzzy::score(&one, text, &mut Room::default(), Some(&mut loose));
            let before = path[..name].chars().count();
            for at in loose {
                let byte = path.char_indices().nth(before + at).map_or(0, |c| c.0);
                add(
                    byte,
                    byte + path[byte..].chars().next().map_or(0, char::len_utf8),
                );
            }
        }
    }
    marks
}

/// Whether a path has every word typed, and none of the ones not wanted.
pub fn fits(query: &Query, home: &Path, path: &[u8]) -> bool {
    query.terms.iter().all(|term| {
        let Some(word) = Word::new(term, home) else {
            return true;
        };
        let typed: Vec<u8> = word
            .parts
            .iter()
            .map(|p| p.text.clone())
            .collect::<Vec<_>>()
            .join(&b'/');
        let whole = Fragment::new(typed, term.case);
        let found = match (word.start && word.parts.len() > 1, word.end) {
            (true, _) => whole.at(path, 0),
            (false, true) => {
                path.len() >= whole.text.len() && whole.is(&path[path.len() - whole.text.len()..])
            }
            _ => whole.find(path, 0).is_some(),
        };
        found != term.negated
    })
}
