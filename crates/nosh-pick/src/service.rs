//! What the daemon does for the pickers: it says the keys, reads the line
//! they are pressed in, remembers where one goes, and has the index brought up
//! to date.

use crate::index::{Kept, skip::expand};
use crate::place;
use crate::simple::mark;
use crate::visits;
use crate::words::now;
use nosh_core::{Call, Reply, Service, Session};
use nosh_spec::Specs;
use std::collections::VecDeque;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

/// How many lines are remembered with the folder they ran in: 32 bytes each.
const LINES: usize = 20_000;
/// An index older than this is looked at again while the shell is used.
const OLD: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
pub struct PickService {
    /// A number for each line that ran and for its folder: never the line,
    /// and never on disk.
    ran: Mutex<Ran>,
    visits: Mutex<()>,
    looking: Arc<AtomicBool>,
}

#[derive(Default)]
struct Ran {
    lines: VecDeque<(u64, u32)>,
    folders: Vec<PathBuf>,
}

impl Ran {
    fn add(&mut self, line: u64, folder: &Path) {
        let known = self.folders.iter().rposition(|f| f == folder);
        let at = known.unwrap_or_else(|| {
            self.folders.push(folder.to_owned());
            self.folders.len() - 1
        });
        if self.lines.len() >= LINES {
            self.lines.pop_front();
        }
        self.lines.push_back((line, u32::try_from(at).unwrap_or(0)));
    }

    /// `number NUL folder NUL ...`, each line once, with its last folder.
    fn tell(&self) -> Vec<u8> {
        let mut seen = std::collections::HashSet::new();
        let mut out = Vec::new();
        for (line, folder) in self.lines.iter().rev() {
            if let Some(folder) = self
                .folders
                .get(*folder as usize)
                .filter(|_| seen.insert(*line))
            {
                out.extend_from_slice(
                    format!("{line:x}\0{}\0", folder.to_string_lossy()).as_bytes(),
                );
            }
        }
        out
    }
}

impl Service for PickService {
    fn kinds(&self) -> &'static [&'static str] {
        &["pick", "pick-at", "pick-ran", "pick-folders", "pick-visit"]
    }

    fn slow(&self, kind: &str) -> bool {
        matches!(kind, "pick-visit" | "pick-ran")
    }

    fn call(&self, call: Call<'_>) -> Reply {
        match call.kind {
            // The keys, in pairs: what each one opens and the key.
            "pick" => {
                self.refresh(call.session, true);
                let pick = &call.session.config().pick;
                let mut fields: Vec<Vec<u8>> = pick
                    .bindings()
                    .into_iter()
                    .flat_map(|(name, key)| [name.into(), key.into_bytes()])
                    .collect();
                fields.extend([
                    b"fzf".to_vec(),
                    u8::from(pick.fzf_keys).to_string().into_bytes(),
                ]);
                // The ones you chose are yours, whatever fzf wants.
                let chosen: Vec<&str> = pick.keys.keys().map(String::as_str).collect();
                fields.extend([b"chosen".to_vec(), chosen.join(" ").into_bytes()]);
                Reply::Fields(fields)
            }
            "pick-at" => Reply::Fields(under(&call)),
            "pick-ran" => {
                let line = call.text(0);
                let (folder, home, lists) = {
                    let shell = call.session.shell();
                    let lists = place::lists(&line, &shell, &Specs);
                    (shell.cwd.clone(), shell.home.clone(), lists)
                };
                self.ran
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .add(mark(&line), &folder);
                // Of what ran, only which lists it used is kept.
                let lists = lists.iter().map(|l| folder.join(expand(&home, l)));
                let lists: Vec<PathBuf> = lists.filter(|l| l.is_file()).collect();
                if !lists.is_empty() {
                    self.used(&visits::wordlists(&home), &lists);
                }
                self.refresh(call.session, false);
                Reply::Later
            }
            "pick-folders" => {
                let ran = self.ran.lock().unwrap_or_else(PoisonError::into_inner);
                Reply::Fields(vec![ran.tell()])
            }
            _ => {
                let folder = PathBuf::from(call.text(0));
                let home = call.session.shell().home.clone();
                // The home is always one key away.
                if folder.is_absolute() && folder != home && folder != Path::new("/") {
                    self.used(&visits::folders(&home), &[folder]);
                }
                Reply::Later
            }
        }
    }
}

impl PickService {
    fn used(&self, file: &Path, paths: &[PathBuf]) {
        let _one = self.visits.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = visits::add(file, paths, now());
    }

    /// Has the index looked at, if it is old and nobody is at it. `settings`:
    /// or if they are others.
    fn refresh(&self, session: &Arc<Session>, settings: bool) {
        let home = session.shell().home.clone();
        let kept = Kept::new(&home, &session.config().pick);
        // At each command it only looks at a date.
        let stale = if settings {
            kept.old(OLD)
        } else {
            kept.age().is_none_or(|age| age > OLD)
        };
        if !kept.wanted() || !stale {
            return;
        }
        if self.looking.swap(true, Ordering::AcqRel) {
            return;
        }
        let looking = self.looking.clone();
        let roots = kept.variables();
        let _ = std::thread::Builder::new()
            .name("index".to_owned())
            .stack_size(128 * 1024)
            .spawn(move || {
                // A shell that is starting goes first.
                std::thread::sleep(Duration::from_millis(1500));
                if let Ok(mut child) = refresher(&roots).spawn() {
                    let _ = child.wait();
                }
                looking.store(false, Ordering::Release);
            });
    }
}

/// The process that brings the index up to date, at the back of the line.
pub fn refresher(variables: &[(&'static str, String)]) -> Command {
    let mut command = Command::new("/proc/self/exe");
    command
        .arg0("nosh")
        .args(["locate", "--refresh", "--quiet"])
        .envs(variables.iter().map(|(k, v)| (*k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    command
}

/// `pick-at`: the cursor, the line and the ones before it. Answers what list
/// goes there, its purpose, the piece that is replaced, what it says now, and
/// whether a blank is needed before.
fn under(call: &Call<'_>) -> Vec<Vec<u8>> {
    let before = decode(call.fields.get(2).map_or(&[][..], Vec::as_slice));
    let line = decode(call.fields.get(1).map_or(&[][..], Vec::as_slice));
    let shell = call.session.shell();
    let cursor = call.number(0);
    let cursor = if shell.multibyte {
        let mut places = line.char_indices().map(|c| c.0).chain([line.len()]);
        places.nth(cursor).unwrap_or(line.len())
    } else {
        cursor.min(line.len())
    };
    let text = format!("{before}{line}");
    let place = place::at(&text, before.len() + cursor, &shell, &Specs);
    let unit = |byte: usize| {
        let part = text.get(before.len()..byte).unwrap_or_default();
        let count = if shell.multibyte {
            part.chars().count()
        } else {
            part.len()
        };
        count.to_string().into_bytes()
    };
    vec![
        place.list.into(),
        place.purpose.into(),
        unit(place.from),
        unit(place.to),
        place.text.into_bytes(),
        u8::from(place.apart).to_string().into_bytes(),
    ]
}

/// One character for each byte that is not UTF-8, as the line editor has them.
fn decode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        out.push_str(chunk.valid());
        out.extend(chunk.invalid().iter().map(|_| '?'));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_that_ran_are_only_numbers() {
        let mut ran = Ran::default();
        ran.add(mark("mysql -psecret"), Path::new("/a"));
        ran.add(mark("ls"), Path::new("/a"));
        ran.add(mark("ls"), Path::new("/b"));
        let told = String::from_utf8(ran.tell()).unwrap();
        assert!(!told.contains("secret"));
        let parts: Vec<&str> = told.split_terminator('\0').collect();
        assert_eq!(parts.len(), 4);
        assert_eq!(
            (parts[0], parts[1]),
            (format!("{:x}", mark("ls")).as_str(), "/b")
        );
        assert_eq!(parts[3], "/a");
        for n in 0..LINES + 10 {
            ran.add(n as u64, Path::new("/c"));
        }
        assert_eq!((ran.lines.len(), ran.folders.len()), (LINES, 3));
    }
}
