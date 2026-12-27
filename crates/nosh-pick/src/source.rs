//! What a picker lists, whatever it is.

use crate::fuzzy::{self, Room};
use crate::list::{Found, List};
use crate::query::Query;
use std::path::PathBuf;
use std::sync::Arc;

/// Something to choose, with all that is drawn of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Item {
    /// What is given back when it is chosen.
    pub value: Vec<u8>,
    /// What is seen, and searched.
    pub text: String,
    /// Where the name starts in a path, in characters: what is before it is
    /// seen less. 0 when it is not a path.
    pub name: usize,
    /// It is theirs: a target.
    pub theirs: bool,
    /// To the right, a column each.
    pub notes: Vec<String>,
    pub show: Show,
}

/// What the preview has to show of it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Show {
    #[default]
    Nothing,
    /// A file or a folder.
    Path(PathBuf),
    /// A wordlist, and what it is for.
    Wordlist(PathBuf, String),
    /// A command line that ran, and facts about it.
    Command(Vec<String>, String),
    /// A template, by its place among all of them.
    Template(usize),
}

pub trait Source: Send + Sync {
    /// Looks for what was typed. `last` is the answer to the search before
    /// this one. `None` if `stop` said so.
    fn search(
        &self,
        typed: &str,
        last: Option<&Arc<dyn Answer>>,
        stop: &(dyn Fn() -> bool + Sync),
    ) -> Option<Arc<dyn Answer>>;

    /// Whether more can come.
    fn busy(&self) -> bool {
        false
    }

    /// The purpose it is limited to, as it is seen; Backspace takes it off.
    fn filter(&self) -> Option<String> {
        None
    }

    fn unfilter(&self) {}

    /// Another order, for the ones that have two; whether it did something.
    fn turn(&self) -> bool {
        false
    }

    /// The ones on the screen. It can take its time to find out more about
    /// them; whether there is something new to draw.
    fn seen(&self, _items: &[Item]) -> bool {
        false
    }
}

pub trait Answer: Send + Sync {
    fn total(&self) -> usize;
    /// Out of how many.
    fn of(&self) -> usize;
    fn item(&self, rank: usize) -> Option<Item>;
    /// The letters of an item that were typed, in characters.
    fn marks(&self, item: &Item) -> Vec<usize>;
    /// The search on the list behind it, for the next one to start from.
    fn found(&self) -> Option<&Found> {
        None
    }
}

/// Makes the item of a line of a list.
pub type Describe = dyn Fn(usize, String, Vec<u8>) -> Item + Send + Sync;

/// The answer of a [`List`].
pub struct Listed {
    pub list: Arc<List>,
    pub found: Found,
    pub describe: Arc<Describe>,
}

impl Listed {
    pub fn search(
        list: &Arc<List>,
        describe: &Arc<Describe>,
        typed: &str,
        last: Option<&Arc<dyn Answer>>,
        stop: &(dyn Fn() -> bool + Sync),
    ) -> Option<Arc<dyn Answer>> {
        let last = last.and_then(|l| l.found());
        let found = list.search(&Query::parse(typed), last, stop)?;
        Some(Arc::new(Self {
            list: list.clone(),
            found,
            describe: describe.clone(),
        }))
    }
}

impl Answer for Listed {
    fn total(&self) -> usize {
        self.found.total()
    }

    fn of(&self) -> usize {
        self.found.seen
    }

    fn item(&self, rank: usize) -> Option<Item> {
        let at = self.found.at(rank)?;
        let (text, data) = self.list.line(at)?;
        Some((self.describe)(at, text, data))
    }

    fn marks(&self, item: &Item) -> Vec<usize> {
        let mut marks = Vec::new();
        fuzzy::score(
            &self.found.query,
            &item.text,
            &mut Room::default(),
            Some(&mut marks),
        );
        marks
    }

    fn found(&self) -> Option<&Found> {
        Some(&self.found)
    }
}

/// Nothing yet.
pub struct Empty;

impl Answer for Empty {
    fn total(&self) -> usize {
        0
    }

    fn of(&self) -> usize {
        0
    }

    fn item(&self, _rank: usize) -> Option<Item> {
        None
    }

    fn marks(&self, _item: &Item) -> Vec<usize> {
        Vec::new()
    }
}
