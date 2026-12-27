//! The numbers of `$NOSH_SECRET_12`. No two secrets of a person ever get the
//! same one: terminals share their history, and a line called back in another
//! one, or next month, must find no value there, never somebody else's.
//!
//! What is kept is only how many there have been.

use crate::folder::private;
use crate::time::Stamp;
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;

/// The first of `count` numbers nobody has.
pub fn take(count: usize) -> u64 {
    let count = u64::try_from(count).unwrap_or(1);
    // Without a place to count, the time does not repeat either.
    from_file(count).unwrap_or_else(|_| u64::try_from(Stamp::now().0).unwrap_or(0))
}

fn place() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    set("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .or_else(|| Some(PathBuf::from(set("HOME")?).join(".local/state")))
        .map(|state| state.join("nosh"))
}

fn from_file(count: u64) -> io::Result<u64> {
    let dir = place().ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&dir)?;
    let mut file = private()
        .read(true)
        .create(true)
        .truncate(false)
        .open(dir.join("secrets-given"))?;
    file.lock()?;
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    let given: u64 = match text.trim() {
        "" => 0,
        number => number.parse().map_err(io::Error::other)?,
    };
    file.rewind()?;
    file.write_all(format!("{}\n", given + count).as_bytes())?;
    Ok(given + 1)
}
