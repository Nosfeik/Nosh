//! Where the wordlists are, by what they are for. This only says where to
//! look: whether a file is there is for the caller to ask.

use crate::pack::{Part, Unpack};
use crate::tool::Text;
use std::sync::OnceLock;

/// A collection (SecLists), which each system puts somewhere else.
#[derive(Debug)]
pub struct Root {
    pub id: &'static str,
    pub text: Text,
    /// Where it can be; the first that exists is the one. `~` is the home.
    pub dirs: Vec<&'static str>,
}

#[derive(Debug)]
pub struct Purpose {
    /// `dirs`, `passwords`, `subdomains`...
    pub name: &'static str,
    pub text: Text,
    /// The best first.
    pub lists: Vec<List>,
}

#[derive(Debug, Clone, Copy)]
pub struct List {
    pub root: &'static str,
    pub path: &'static str,
    /// Its name in an older version of the collection.
    pub was: &'static str,
    /// It comes compressed.
    pub packed: bool,
}

fn both() -> &'static (Vec<Root>, Vec<Purpose>) {
    static ALL: OnceLock<(Vec<Root>, Vec<Purpose>)> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut from = Unpack::part(Part::Wordlists);
        let roots = from.list(|from| Root {
            id: from.text(),
            text: from.both(),
            dirs: from.strings(),
        });
        let purposes = from.list(|from| Purpose {
            name: from.text(),
            text: from.both(),
            lists: from.list(|from| List {
                root: from.text(),
                path: from.text(),
                was: from.text(),
                packed: from.number() == 1,
            }),
        });
        (roots, purposes)
    })
}

pub fn roots() -> &'static [Root] {
    &both().0
}

pub fn purposes() -> &'static [Purpose] {
    &both().1
}

pub fn purpose(name: &str) -> Option<&'static Purpose> {
    purposes().iter().find(|p| p.name == name)
}
