//! What takes long to find out: worked out away from the prompt, and
//! remembered for the next ones.
//!
//! Twenty pieces can ask at the same time in a new folder, and nearly all of
//! them have nothing to say. They wait in a line, and a few threads take them
//! in turn: the prompt never starts more than one, and is told of all of them
//! together.

use super::{Around, Said};
use crate::git::SETTLE;
use nosh_config::section::{Own, Piece};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

/// Answers kept at most.
const MOST: usize = 512;
/// Questions waiting at most.
const WAITING: usize = 256;
/// Threads at the same time. One that waits for a disk that does not answer
/// stays there, and must not bring others with it.
const THREADS: usize = 8;

/// Whoever hears that something has changed asks for all again: with this, one
/// that always changes does not go round and round.
const SOON: Duration = Duration::from_millis(100);

/// What an answer depends on.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Key {
    piece: Piece,
    cwd: PathBuf,
    vars: BTreeMap<String, String>,
    /// Of the folders with programs: there are many, and every piece asks at
    /// every prompt.
    path: u64,
    own: Own,
}

#[derive(Clone, Default)]
struct Answer {
    said: Option<Said>,
    /// When it was found out; `None` while the first time has not ended.
    when: Option<Instant>,
    working: bool,
}

/// Something to find out, and whom to tell.
struct Question {
    key: Key,
    around: Around,
    find: fn(&Around) -> Option<Said>,
    asked: Instant,
    changed: Box<dyn FnOnce() + Send>,
}

#[derive(Default)]
struct State {
    known: HashMap<Key, Answer>,
    line: VecDeque<Question>,
    threads: usize,
    /// The ones that are finding something out: the others are about to look
    /// at the line.
    busy: usize,
    /// Whom to tell that something has changed, and when.
    owed: Vec<Box<dyn FnOnce() + Send>>,
    due: Option<Instant>,
    /// One of them is there for all that had nothing to say: it only matters
    /// to who still says what it said in another folder.
    quiet: bool,
}

#[derive(Default)]
pub struct Later {
    state: Mutex<State>,
    /// There is something new in the line.
    more: Condvar,
}

/// What is known without waiting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Known {
    Yes(Option<Said>),
    /// Nobody had asked it here.
    NotYet,
}

impl Later {
    /// What `piece` says as far as it is known. It is found out again if the
    /// answer is older than `trust`, and without `ask`, when no command has
    /// run, never before [`SOON`]. `changed` is called from another thread,
    /// and only if it is another answer.
    pub fn ask(
        self: &Arc<Self>,
        piece: Piece,
        around: Around,
        find: fn(&Around) -> Option<Said>,
        (ask, trust): (bool, Duration),
        changed: impl FnOnce() + Send + 'static,
    ) -> Known {
        let key = Key {
            piece,
            cwd: around.here.cwd.clone(),
            vars: around.vars.clone(),
            path: {
                let mut hasher = DefaultHasher::new();
                around.here.path.hash(&mut hasher);
                hasher.finish()
            },
            own: around.own.clone(),
        };
        let mut state = self.lock();
        let now = state.known.get(&key).cloned().unwrap_or_default();
        let answer = match now.when {
            Some(_) => Known::Yes(now.said),
            None => Known::NotYet,
        };
        let trust = if ask { trust } else { trust.max(SOON) };
        let good = now.when.is_some_and(|when| when.elapsed() < trust);
        let full = state.line.len() >= WAITING;
        if now.working || good || full {
            return answer;
        }
        if state.known.len() >= MOST {
            state.known.retain(|_, answer| answer.working);
        }
        state.known.entry(key.clone()).or_default().working = true;
        state.line.push_back(Question {
            key,
            around,
            find,
            asked: Instant::now(),
            changed: Box::new(changed),
        });
        self.more.notify_one();
        // The one that comes calls others if it finds more waiting.
        if state.busy == state.threads {
            self.start(&mut state);
        }
        answer
    }

    /// One more thread for the line.
    fn start(self: &Arc<Self>, state: &mut State) {
        if state.threads == THREADS {
            return;
        }
        let later = self.clone();
        let started = std::thread::Builder::new()
            .name("pieces".to_owned())
            .stack_size(512 * 1024)
            .spawn(move || later.work());
        if started.is_ok() {
            state.threads += 1;
        } else if state.threads == 0 {
            // Nobody will come: it is asked again at the next prompt.
            for question in state.line.drain(..) {
                state.known.remove(&question.key);
            }
        }
    }

    /// Answers what is in the line until there is nothing, and tells.
    fn work(self: Arc<Self>) {
        let mut state = self.lock();
        loop {
            let left = state
                .due
                .map(|due| due.saturating_duration_since(Instant::now()));
            if left.is_some_and(|left| left.is_zero()) {
                let owed = std::mem::take(&mut state.owed);
                (state.due, state.quiet) = (None, false);
                drop(state);
                for changed in owed {
                    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(changed));
                }
                state = self.lock();
                continue;
            }
            let Some(question) = state.line.pop_front() else {
                let Some(left) = left else {
                    state.threads -= 1;
                    return;
                };
                let waited = self.more.wait_timeout(state, left);
                state = waited.unwrap_or_else(PoisonError::into_inner).0;
                continue;
            };
            state.busy += 1;
            // This one can take long: somebody else sees to the rest.
            let rest = !state.line.is_empty() || state.due.is_some();
            if rest && state.busy == state.threads {
                self.start(&mut state);
            }
            drop(state);
            let Question {
                key,
                around,
                find,
                asked,
                changed,
            } = question;
            // Files of others can be broken in ways nobody thought of.
            let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| find(&around)));
            let said = found.ok().flatten();
            state = self.lock();
            state.busy -= 1;
            let nothing = said.is_none();
            let answer = state.known.entry(key).or_default();
            let (first, other) = (answer.when.is_none(), answer.said != said);
            *answer = Answer {
                said,
                when: Some(Instant::now()),
                working: false,
            };
            if other || first && nothing && !state.quiet {
                state.quiet |= !other;
                state.owed.push(changed);
                let due = asked + SETTLE;
                state.due = Some(state.due.map_or(due, |before| before.max(due)));
            }
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Here, kind};
    use super::*;
    use nosh_core::Shared;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc;

    fn around(cwd: &str) -> Around {
        let here = Here {
            cwd: PathBuf::from(cwd),
            home: PathBuf::from("/"),
            path: Vec::new(),
            ran: None,
            slow: 10,
            shared: Arc::new(Shared::new(None)),
            files: Arc::default(),
        };
        let vars = BTreeMap::new();
        Around::new(&Arc::new(here), kind(Piece::Python), &vars, None, true)
    }

    fn slowly(around: &Around) -> Option<Said> {
        std::thread::sleep(Duration::from_millis(40));
        Some(Said::new(around.cwd().display().to_string()))
    }

    /// Twenty at once, one of them stuck and another one broken: all but those
    /// have their answer, and who asked is not told twenty times of nothing.
    #[test]
    fn a_line_of_many() {
        let later = Arc::new(Later::default());
        let (tell, told) = mpsc::channel();
        fn find(around: &Around) -> Option<Said> {
            match around.cwd().to_str() {
                Some("/stuck") => std::thread::sleep(Duration::from_secs(1)),
                Some("/broken") => std::panic::resume_unwind(Box::new(())),
                Some("/says") => return Some(Said::new("yes")),
                _ => {}
            }
            None
        }
        let ask = |cwd: &str| {
            let (tell, name) = (tell.clone(), cwd.to_owned());
            let changed = move || tell.send(name).unwrap();
            let trust = Duration::from_secs(60);
            later.ask(Piece::Python, around(cwd), find, (true, trust), changed)
        };
        let start = Instant::now();
        let mut names = vec!["/stuck".to_owned(), "/broken".to_owned()];
        names.extend((0..40).map(|n| format!("/{n}")));
        names.push("/says".to_owned());
        for name in &names {
            assert_eq!(ask(name), Known::NotYet);
        }
        assert!(start.elapsed() < Duration::from_millis(500), "it waited");
        while told.recv_timeout(Duration::from_secs(5)).unwrap() != "/says" {}
        std::thread::sleep(Duration::from_millis(100));
        assert!(start.elapsed() >= SETTLE, "too soon for the shell");
        for name in &names[1..] {
            assert_ne!(ask(name), Known::NotYet, "{name}");
        }
        assert_eq!(ask("/says"), Known::Yes(Some(Said::new("yes"))));
        assert!(told.try_iter().count() <= THREADS, "too many words");
    }

    /// A piece that comes when its command is written: no command ran since
    /// the prompt, but something may have changed since it was here.
    #[test]
    fn what_is_old_is_looked_at_again() {
        static TIMES: AtomicUsize = AtomicUsize::new(0);
        fn find(_: &Around) -> Option<Said> {
            let times = TIMES.fetch_add(1, Ordering::Relaxed);
            Some(Said::new(["lab", "prod"][times.min(1)]))
        }
        let later = Arc::new(Later::default());
        let (tell, told) = mpsc::channel();
        let ask = || {
            let tell = tell.clone();
            let changed = move || tell.send(()).unwrap();
            let trust = Duration::from_millis(1);
            later.ask(Piece::Python, around("/x"), find, (false, trust), changed)
        };
        assert_eq!(ask(), Known::NotYet);
        told.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(ask(), Known::Yes(Some(Said::new("lab"))));
        std::thread::sleep(SOON + Duration::from_millis(20));
        ask();
        told.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(ask(), Known::Yes(Some(Said::new("prod"))));
    }

    #[test]
    fn nobody_waits_and_nothing_is_asked_twice() {
        let later = Arc::new(Later::default());
        let (tell, told) = mpsc::channel();
        let ask = |cwd: &str, again: bool, trust: u64| {
            let tell = tell.clone();
            let start = Instant::now();
            let trust = Duration::from_millis(trust);
            let known = later.ask(
                Piece::Python,
                around(cwd),
                slowly,
                (again, trust),
                move || {
                    tell.send(()).unwrap();
                },
            );
            assert!(start.elapsed() < Duration::from_millis(30), "it waited");
            known
        };
        assert_eq!(ask("/a", true, 5000), Known::NotYet);
        assert_eq!(ask("/a", true, 5000), Known::NotYet);
        told.recv_timeout(Duration::from_secs(5)).unwrap();
        let said = Known::Yes(Some(Said::new("/a")));
        assert_eq!(ask("/a", true, 5000), said);
        // Old enough to look again: what was known is said meanwhile, and
        // nobody is told of the same answer.
        assert_eq!(ask("/a", true, 0), said);
        assert!(told.recv_timeout(Duration::from_millis(200)).is_err());
        // Another folder is another question.
        assert_eq!(ask("/b", true, 5000), Known::NotYet);
        told.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(ask("/b", false, 0), Known::Yes(Some(Said::new("/b"))));
    }
}
