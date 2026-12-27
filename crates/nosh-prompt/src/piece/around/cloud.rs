//! What the pieces of the clouds have in common.

use super::super::{Around, Cost, Said};
use crate::text::middle;
use std::path::PathBuf;
use std::time::Duration;

/// They are read each time their command is written: the one before it may
/// have been `kubectl config use-context prod`, and nobody should go on
/// thinking that it is the lab.
pub const COST: Cost = Cost::Slow {
    trust: Duration::from_millis(100),
};

/// For what is there at every prompt, whatever is typed.
pub const CALM: Cost = Cost::Slow {
    trust: Duration::from_millis(500),
};

/// The longest name of a cluster or a project that is written whole.
const LONG: usize = 48;

/// A name of something far away: as whole as it can be, because the colors by
/// what it says look at it, and `short` when room is.
pub fn named(name: &str, short: &str) -> Option<Said> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let said = Said::new(middle(name, LONG));
    Some(match short.trim() {
        "" => said,
        short if short == name && name.chars().count() <= SHORT => said,
        short => said.short(middle(short, SHORT)),
    })
}

const SHORT: usize = 20;

/// The folder of the settings of a program: what its variable says, or this
/// one of the home.
pub fn folder(around: &Around, var: &str, usual: &str) -> PathBuf {
    match around.var(var) {
        Some(folder) => around.path(folder),
        None => around.home().join(usual),
    }
}
