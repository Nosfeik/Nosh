//! What is used and how often: the folders one goes to, the wordlists one
//! takes. The more and the more lately, the closer to the top.

use crate::disk;
use std::ffi::OsString;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Visit {
    pub path: PathBuf,
    pub times: u32,
    pub last: i64,
}

/// The ones that are kept.
const MOST: usize = 1000;

impl Visit {
    /// How much it matters now.
    fn weight(&self, now: i64) -> u64 {
        let age = now.saturating_sub(self.last);
        let fresh = match age {
            ..3_600 => 16,
            3_600..86_400 => 8,
            86_400..604_800 => 4,
            604_800..2_592_000 => 2,
            _ => 1,
        };
        u64::from(self.times) * fresh
    }
}

/// The one that matters most first.
pub fn read(file: &Path, now: i64) -> Vec<Visit> {
    let bytes = std::fs::read(file).unwrap_or_default();
    let mut visits: Vec<Visit> = bytes
        .split(|b| *b == 0)
        .filter_map(|line| {
            let mut parts = line.splitn(3, |b| *b == b' ');
            let mut number = || std::str::from_utf8(parts.next()?).ok()?.parse::<i64>().ok();
            let (times, last) = (number()?, number()?);
            Some(Visit {
                times: u32::try_from(times).ok()?,
                last,
                path: OsString::from_vec(parts.next()?.to_vec()).into(),
            })
        })
        .collect();
    visits.sort_by_key(|v| std::cmp::Reverse((v.weight(now), v.last)));
    visits
}

/// One more time.
pub fn add(file: &Path, paths: &[PathBuf], now: i64) -> io::Result<()> {
    let mut visits = read(file, now);
    for path in paths {
        match visits.iter_mut().find(|v| v.path == *path) {
            Some(visit) => {
                visit.times = visit.times.saturating_add(1);
                visit.last = now;
            }
            None => visits.insert(
                0,
                Visit {
                    path: path.clone(),
                    times: 1,
                    last: now,
                },
            ),
        }
    }
    visits.truncate(MOST);
    let mut text = Vec::new();
    for visit in visits {
        text.extend_from_slice(format!("{} {} ", visit.times, visit.last).as_bytes());
        text.extend_from_slice(visit.path.as_os_str().as_bytes());
        text.push(0);
    }
    disk::replace(file, &text)
}

pub fn folders(home: &Path) -> PathBuf {
    disk::state(home).join("folders")
}

pub fn wordlists(home: &Path) -> PathBuf {
    disk::state(home).join("wordlists")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_used_more_and_lately_goes_first() {
        let dir = std::env::temp_dir().join(format!("nosh-visits-{}", std::process::id()));
        let file = dir.join("folders");
        let go = |path: &str, now: i64| add(&file, &[PathBuf::from(path)], now).unwrap();
        const DAY: i64 = 86_400;
        for _ in 0..5 {
            go("/old", 0);
        }
        go("/a b\nc", 100 * DAY);
        go("/new", 100 * DAY);
        go("/new", 100 * DAY + 5);
        let seen: Vec<_> = read(&file, 100 * DAY + 10)
            .into_iter()
            .map(|v| (v.path, v.times))
            .collect();
        assert_eq!(
            seen,
            [
                ("/new".into(), 2),
                ("/a b\nc".into(), 1),
                ("/old".into(), 5)
            ]
        );
        std::fs::write(&file, b"nonsense\0" as &[u8]).unwrap();
        assert!(read(&file, 0).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
