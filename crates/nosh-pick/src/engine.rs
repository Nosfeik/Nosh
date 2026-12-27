//! The thread that searches, so that the one that draws never waits for it.

use crate::source::{Answer, Source};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

/// Where everybody leaves word for the one that searches. Whoever fills a
/// list tells it here that there is more.
#[derive(Default)]
pub struct Desk {
    state: Mutex<State>,
    changed: Condvar,
    /// Of the last thing typed: a search of an older one stops.
    turn: AtomicU64,
}

#[derive(Default)]
struct State {
    typed: Option<String>,
    /// Raised when there is more to search.
    news: u64,
    done: Option<Done>,
    closed: bool,
}

/// What a search gave.
#[derive(Clone)]
pub struct Done {
    pub turn: u64,
    /// How much news there was when it started.
    pub news: u64,
    pub answer: Arc<dyn Answer>,
}

/// While a list is being filled it is searched again now and then: at once the
/// first times, since most lists come whole, and then this often at most.
const BREATH: Duration = Duration::from_millis(25);

impl Desk {
    /// There is more to search, or it is another list.
    pub fn news(&self) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.news += 1;
        self.changed.notify_all();
    }

    /// Something else was typed. Gives the number its answer will have.
    pub fn ask(&self, typed: &str) -> u64 {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.typed = Some(typed.to_owned());
        let turn = self.turn.fetch_add(1, Ordering::AcqRel) + 1;
        self.changed.notify_all();
        turn
    }

    pub fn take(&self) -> Option<Done> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.done.take()
    }

    /// Whether there is something that an answer did not know about.
    pub fn newer(&self, news: u64) -> bool {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.news != news
    }

    pub fn close(&self) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.closed = true;
        self.turn.fetch_add(1, Ordering::AcqRel);
        self.changed.notify_all();
    }

    /// Searches until it is closed, calling `tell` after each answer.
    pub fn serve(&self, source: &dyn Source, tell: impl Fn()) {
        let mut typed: Option<String> = None;
        let mut last: Option<Arc<dyn Answer>> = None;
        let mut seen = 0;
        let mut pause = Duration::ZERO;
        loop {
            let (turn, news) = {
                let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
                loop {
                    if state.closed {
                        return;
                    }
                    if let Some(new) = state.typed.take() {
                        pause = Duration::from_millis(1);
                        typed = Some(new);
                        break;
                    }
                    if typed.is_some() && state.news != seen {
                        break;
                    }
                    state = self
                        .changed
                        .wait(state)
                        .unwrap_or_else(PoisonError::into_inner);
                }
                (self.turn.load(Ordering::Acquire), state.news)
            };
            let Some(text) = &typed else { continue };
            seen = news;
            let stop = || self.turn.load(Ordering::Relaxed) != turn;
            let Some(answer) = source.search(text, last.as_ref(), &stop) else {
                continue;
            };
            last = Some(answer.clone());
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.done = Some(Done { turn, news, answer });
            tell();
            // A key ends the pause; more of the list does not.
            let _ = self
                .changed
                .wait_timeout_while(state, pause, |s| s.typed.is_none() && !s.closed);
            pause = (pause * 2).min(BREATH);
        }
    }
}
