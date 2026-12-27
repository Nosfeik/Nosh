//! A list that can be searched while it is still being filled, of up to
//! millions of lines.
//!
//! The lines live in blocks that do not change once they are full; the search
//! goes over the blocks with several threads, and remembers which lines each
//! block had so that the next letter only looks at those.

use crate::fold::letters;
use crate::fuzzy::{self, Room};
use crate::query::Query;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

const BLOCK: usize = 1024;
/// So many of the first ones are put in order at once; the rest, when
/// somebody goes that far down.
const FIRST: usize = 512;

/// Lines and what is known of each one, in as little room as they need.
#[derive(Clone, Default)]
struct Block {
    text: String,
    ends: Vec<u32>,
    data: Vec<u8>,
    data_ends: Vec<u32>,
    letters: Vec<u32>,
}

impl Block {
    fn len(&self) -> usize {
        self.ends.len()
    }

    fn text(&self, at: usize) -> &str {
        let from = at.checked_sub(1).map_or(0, |b| self.ends[b] as usize);
        &self.text[from..self.ends[at] as usize]
    }

    fn data(&self, at: usize) -> &[u8] {
        let from = at.checked_sub(1).map_or(0, |b| self.data_ends[b] as usize);
        &self.data[from..self.data_ends[at] as usize]
    }

    fn push(&mut self, text: &str, data: &[u8]) {
        self.text.push_str(text);
        self.data.extend_from_slice(data);
        self.ends.push(short(self.text.len()));
        self.data_ends.push(short(self.data.len()));
        self.letters.push(letters(text));
    }
}

fn short(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

#[derive(Default)]
pub struct List {
    /// All of them full but the last.
    blocks: RwLock<Vec<Arc<Block>>>,
    done: AtomicBool,
    /// In the order they came, however well they match.
    pub as_it_came: AtomicBool,
    /// Between equals the shorter first, instead of the one that came first.
    short_first: bool,
}

impl List {
    pub fn short_first() -> Self {
        Self {
            short_first: true,
            ..Self::default()
        }
    }

    pub fn len(&self) -> usize {
        let blocks = self.blocks.read().unwrap_or_else(PoisonError::into_inner);
        blocks
            .last()
            .map_or(0, |last| (blocks.len() - 1) * BLOCK + last.len())
    }

    /// Whether nothing else will come.
    pub fn done(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }

    /// The text and the data of a line.
    pub fn line(&self, at: usize) -> Option<(String, Vec<u8>)> {
        let blocks = self.blocks.read().unwrap_or_else(PoisonError::into_inner);
        let block = blocks.get(at / BLOCK)?;
        let at = at % BLOCK;
        (at < block.len()).then(|| (block.text(at).to_owned(), block.data(at).to_vec()))
    }

    fn blocks(&self) -> Vec<Arc<Block>> {
        self.blocks
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// Fills a list, from one thread.
pub struct Feed<'a> {
    list: Arc<List>,
    open: Block,
    /// Of the open block, how many are already in the list.
    shown: usize,
    /// Called when there is more to see.
    tell: Box<dyn Fn() + Send + 'a>,
}

impl<'a> Feed<'a> {
    pub fn new(list: Arc<List>, tell: impl Fn() + Send + 'a) -> Self {
        Self {
            list,
            open: Block::default(),
            shown: 0,
            tell: Box::new(tell),
        }
    }

    pub fn push(&mut self, text: &str, data: &[u8]) {
        self.open.push(text, data);
        if self.open.len() == BLOCK {
            self.put();
            self.shown = 0;
            // The first ones as soon as they are there; then now and then.
            if self.list.len() / BLOCK % 32 == 1 {
                (self.tell)();
            }
        }
    }

    /// Shows what there is so far: before waiting for more.
    pub fn flush(&mut self) {
        if self.shown < self.open.len() {
            self.put();
            (self.tell)();
        }
    }

    fn put(&mut self) {
        let block = Arc::new(if self.open.len() == BLOCK {
            std::mem::take(&mut self.open)
        } else {
            self.open.clone()
        });
        let full = block.len();
        let mut blocks = self
            .list
            .blocks
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if self.shown > 0 {
            blocks.pop();
        }
        blocks.push(block);
        self.shown = full;
    }
}

impl Drop for Feed<'_> {
    fn drop(&mut self) {
        if self.shown < self.open.len() {
            self.put();
        }
        self.list.done.store(true, Ordering::Release);
        (self.tell)();
    }
}

/// What a search found, in order as far as it was asked for.
pub struct Found {
    pub query: Query,
    /// Which list it is of: its address, that whoever has this keeps alive.
    list: usize,
    /// How many lines were looked at.
    pub seen: usize,
    /// For each block, how many lines it had and which ones match.
    blocks: Vec<(usize, Arc<Part>)>,
    total: usize,
    flat: bool,
    order: Mutex<Order>,
}

#[derive(Default)]
struct Part {
    keys: Vec<u64>,
    /// Lines that do not, but could with more letters.
    weak: Vec<u16>,
}

#[derive(Default)]
struct Order {
    keys: Vec<u64>,
    sorted: usize,
}

/// Points, length and place in one number, the best the lowest.
fn key(points: i32, length: usize, at: usize) -> u64 {
    let points = 0xffff - points.clamp(0, 0xffff) as u64;
    points << 48 | (length.min(0xffff) as u64) << 32 | at as u64
}

impl Found {
    pub fn total(&self) -> usize {
        self.total
    }

    /// The line at a place of the order.
    pub fn at(&self, rank: usize) -> Option<usize> {
        if self.query.is_empty() {
            return (rank < self.total).then_some(rank);
        }
        let mut order = self.order.lock().unwrap_or_else(PoisonError::into_inner);
        if rank >= order.sorted {
            order.sort(rank);
        }
        order.keys.get(rank).map(|key| (key & 0xffff_ffff) as usize)
    }
}

impl Order {
    /// Puts in order up to `rank`, and some more.
    fn sort(&mut self, rank: usize) {
        if self.sorted == self.keys.len() {
            return;
        }
        let upto = (rank + 1).next_multiple_of(FIRST);
        let sorted = self.sorted;
        let rest = &mut self.keys[sorted..];
        if upto < 8 * FIRST && upto - sorted < rest.len() {
            rest.select_nth_unstable(upto - sorted);
            rest[..upto - sorted].sort_unstable();
            self.sorted = upto;
        } else {
            rest.sort_unstable();
            self.sorted = self.keys.len();
        }
    }
}

impl List {
    /// Looks for what was typed in all the lines there are, or only in those
    /// that `last` left when that is enough. `None` if `stop` said so.
    pub fn search(
        &self,
        query: &Query,
        last: Option<&Found>,
        stop: &(dyn Fn() -> bool + Sync),
    ) -> Option<Found> {
        let blocks = self.blocks();
        let seen = blocks
            .last()
            .map_or(0, |last| (blocks.len() - 1) * BLOCK + last.len());
        let list = std::ptr::from_ref(self) as usize;
        let mut found = Found {
            query: query.clone(),
            list,
            seen,
            blocks: Vec::new(),
            total: seen,
            flat: false,
            order: Mutex::default(),
        };
        if query.is_empty() {
            return Some(found);
        }
        let last =
            last.filter(|l| l.list == list && !l.query.is_empty() && query.narrows(&l.query));
        let flat = self.as_it_came.load(Ordering::Relaxed);
        let same = last.is_some_and(|l| l.query == *query && l.flat == flat);
        let wanted = query
            .terms
            .iter()
            .filter(|t| !t.negated)
            .flat_map(|t| &t.text)
            .fold(0, |all, c| all | letters(c.encode_utf8(&mut [0; 4])));

        let next = AtomicUsize::new(0);
        let halt = AtomicBool::new(false);
        let work = || {
            let mut mine = Vec::new();
            let mut room = Room::default();
            loop {
                let at = next.fetch_add(1, Ordering::Relaxed);
                let Some(block) = blocks.get(at) else { break };
                if halt.load(Ordering::Relaxed) || stop() {
                    halt.store(true, Ordering::Relaxed);
                    break;
                }
                // What this block had the last time.
                let known = last
                    .and_then(|l| l.blocks.get(at))
                    .filter(|k| k.0 == block.len());
                if let Some(known) = known.filter(|_| same) {
                    mine.push((at, block.len(), known.1.clone()));
                    continue;
                }
                let mut part = Part::default();
                let mut look = |line: usize| {
                    if block.letters[line] & wanted != wanted {
                        return;
                    }
                    let text = block.text(line);
                    let points = fuzzy::score(query, text, &mut room, None);
                    if points == Some(fuzzy::WEAK) {
                        part.weak.push(u16::try_from(line).unwrap_or(0));
                    } else if let Some(points) = points {
                        let length = if self.short_first { text.len() } else { 0 };
                        let (points, length) = if flat { (0, 0) } else { (points, length) };
                        part.keys.push(key(points, length, at * BLOCK + line));
                    }
                };
                match known {
                    Some((_, known)) => {
                        for key in &known.keys {
                            look((*key & 0xffff_ffff) as usize % BLOCK);
                        }
                        known.weak.iter().for_each(|line| look(usize::from(*line)));
                    }
                    None => (0..block.len()).for_each(look),
                }
                mine.push((at, block.len(), Arc::new(part)));
            }
            mine
        };
        let mut parts = in_threads(blocks.len().div_ceil(4), work);
        if halt.load(Ordering::Relaxed) {
            return None;
        }
        parts.sort_unstable_by_key(|p| p.0);
        let total = parts.iter().map(|p| p.2.keys.len()).sum();
        let mut keys = Vec::with_capacity(total);
        for part in &parts {
            keys.extend_from_slice(&part.2.keys);
        }
        found.total = total;
        found.flat = flat;
        found.blocks = parts.into_iter().map(|p| (p.1, p.2)).collect();
        let mut order = Order { keys, sorted: 0 };
        if total > 0 {
            order.sort(0);
        }
        found.order = Mutex::new(order);
        Some(found)
    }
}

/// Runs the same work in as many threads as are worth it, this one included.
pub fn in_threads<T: Send>(worth: usize, work: impl Fn() -> Vec<T> + Sync) -> Vec<T> {
    let threads = threads().min(worth.max(1));
    if threads == 1 {
        return work();
    }
    std::thread::scope(|scope| {
        let others: Vec<_> = (1..threads)
            .filter_map(|_| std::thread::Builder::new().spawn_scoped(scope, &work).ok())
            .collect();
        let mut all = work();
        for other in others {
            all.extend(other.join().unwrap_or_default());
        }
        all
    })
}

pub fn threads() -> usize {
    static COUNT: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *COUNT.get_or_init(|| std::thread::available_parallelism().map_or(2, |n| n.get().min(12)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(lines: impl IntoIterator<Item = String>) -> Arc<List> {
        let list = Arc::new(List::short_first());
        let mut feed = Feed::new(list.clone(), || {});
        for (at, line) in lines.into_iter().enumerate() {
            feed.push(&line, at.to_string().as_bytes());
        }
        drop(feed);
        list
    }

    fn lines(list: &List, found: &Found) -> Vec<String> {
        (0..found.total())
            .map(|rank| list.line(found.at(rank).unwrap()).unwrap().0)
            .collect()
    }

    fn go(list: &List, typed: &str, last: Option<&Found>) -> Found {
        list.search(&Query::parse(typed), last, &|| false).unwrap()
    }

    #[test]
    fn many_lines_in_order_and_with_their_data() {
        let list = list((0..5000).map(|n| format!("line-{n}")));
        assert_eq!((list.len(), list.done()), (5000, true));
        assert_eq!(
            list.line(4999),
            Some(("line-4999".into(), b"4999".to_vec()))
        );
        assert_eq!(list.line(5000), None);
        let all = go(&list, "", None);
        assert_eq!(
            (all.total(), all.at(1234), all.at(5000)),
            (5000, Some(1234), None)
        );
        let found = go(&list, "'-499", None);
        assert_eq!(
            lines(&list, &found)[..3],
            ["line-499", "line-4990", "line-4991"]
        );
        assert_eq!(found.total(), 11);
        let found = go(&list, "line", None);
        assert_eq!(found.total(), 5000);
        // All in order, however far one goes.
        let seen = lines(&list, &found);
        assert_eq!(seen[0], "line-0");
        assert_eq!(seen[4999], "line-4999");
    }

    #[test]
    fn a_letter_more_gives_the_same_as_from_the_start() {
        let list = list((0..9000).map(|n| format!("{:x}/{}-{}", n * 7919, n % 97, n)));
        let mut last = go(&list, "", None);
        for typed in ["1", "1a", "1a/", "1a/3", "1a/3 9", "1a/3 9 !7", "1a/3", "1"] {
            let next = go(&list, typed, Some(&last));
            assert_eq!(
                lines(&list, &next),
                lines(&list, &go(&list, typed, None)),
                "{typed}"
            );
            last = next;
        }
    }

    #[test]
    fn it_can_be_searched_while_it_grows() {
        let told = Arc::new(AtomicUsize::new(0));
        let list = Arc::new(List::default());
        let count = told.clone();
        let mut feed = Feed::new(list.clone(), move || {
            count.fetch_add(1, Ordering::Relaxed);
        });
        feed.push("one", b"");
        assert_eq!(list.len(), 0);
        feed.flush();
        feed.flush();
        assert_eq!((list.len(), told.load(Ordering::Relaxed)), (1, 1));
        let found = go(&list, "o", None);
        for n in 0..3000 {
            feed.push(&format!("two {n}"), b"x");
        }
        feed.flush();
        assert_eq!(list.len(), 3001);
        assert!(!list.done());
        let found = go(&list, "o", Some(&found));
        assert_eq!((found.total(), found.seen), (3001, 3001));
        assert_eq!(found.at(0), Some(0));
        drop(feed);
        assert!(list.done());
        assert_eq!(list.line(3000), Some(("two 2999".into(), b"x".to_vec())));
    }

    #[test]
    fn it_stops_when_told() {
        let list = list((0..5000).map(|n| n.to_string()));
        assert!(list.search(&Query::parse("1"), None, &|| true).is_none());
    }

    /// `cargo test --release -p nosh-pick how_long -- --ignored --nocapture`
    #[test]
    #[ignore = "only to measure"]
    fn how_long_a_million_lines_take() {
        let list = list((0..1_000_000u32).map(|n| {
            let mix = n.wrapping_mul(2_654_435_761);
            format!("Discovery/{mix:x}/raft-{}-list-{n}.txt", n % 977)
        }));
        for typed in [
            "r",
            "ra",
            "raft",
            "raft 77",
            "raft 77 9f",
            "'raft",
            "zq",
            "txt$",
        ] {
            let mut times = Vec::new();
            let mut total = 0;
            for _ in 0..9 {
                let start = std::time::Instant::now();
                total = go(&list, typed, None).total();
                times.push(start.elapsed());
            }
            times.sort_unstable();
            println!(
                "{typed:12} {total:8} found  {:?} to {:?}",
                times[4], times[8]
            );
        }
    }
}
