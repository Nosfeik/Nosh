//! Where nosh keeps what it learns, only for the eyes of its user.

use std::fs::{DirBuilder, File};
use std::io;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

fn from_env(name: &str, home: &Path, usual: &str) -> PathBuf {
    std::env::var_os(name)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home.join(usual))
        .join("nosh")
}

/// What can be made again: the index, how many lines a wordlist has.
pub fn cache(home: &Path) -> PathBuf {
    from_env("XDG_CACHE_HOME", home, ".cache")
}

/// What cannot: which wordlists are used, which folders are visited.
pub fn state(home: &Path) -> PathBuf {
    from_env("XDG_STATE_HOME", home, ".local/state")
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map_or_else(|| PathBuf::from("/"), PathBuf::from)
}

pub fn private_dir(dir: &Path) -> io::Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(dir)
}

/// A new file, only ours.
pub fn private_file(path: &Path) -> io::Result<File> {
    File::options()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)
}

/// Writes a small file in one step.
pub fn replace(path: &Path, text: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        private_dir(dir)?;
    }
    let new = path.with_extension(format!("{}.new", std::process::id()));
    let result = private_file(&new)
        .and_then(|mut file| io::Write::write_all(&mut file, text))
        .and_then(|()| std::fs::rename(&new, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&new);
    }
    result
}
