//! What the daemon answers to the shells and to the `nosh` command.

use crate::folder::{Folder, good_name};
use crate::keeper::{Keeper, keeper};
use crate::log::{self, Start};
use crate::time::Stamp;
use crate::{line, number, redact};
use nosh_config::section::{Engage, Secrets};
use nosh_core::{Call, Reply, Service, Shell};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

pub struct EngageService {
    keeper: Arc<Keeper>,
}

impl Default for EngageService {
    fn default() -> Self {
        Self {
            keeper: keeper().clone(),
        }
    }
}

impl Service for EngageService {
    fn kinds(&self) -> &'static [&'static str] {
        &["engage", "history", "log-start", "log-end"]
    }

    fn call(&self, call: Call<'_>) -> Reply {
        match call.kind {
            // `hello`: a shell that wants to be told from now on. `refresh`:
            // the files have just changed.
            "engage" => {
                if call.text(0) == "hello" {
                    self.keeper.add(call.session);
                }
                self.keeper.refresh(&call.session.shared);
                Reply::Fields(fields(self.keeper.current().pairs()))
            }
            "history" => {
                let settings = &call.session.config().engage;
                let shell = call.session.shell();
                let known: Vec<String> = (1..call.fields.len()).map(|n| call.text(n)).collect();
                Reply::Fields(fields(history(
                    &call.text(0),
                    &known,
                    &shell,
                    &call.session.shared.disk,
                    settings,
                )))
            }
            "log-start" | "log-end" => {
                // An editor of the files, or `nosh` in a container that shares
                // them: this is when it is noticed.
                self.keeper.refresh(&call.session.shared);
                let _ = write_down(&call);
                Reply::Later
            }
            _ => Reply::Error("unknown request".to_owned()),
        }
    }
}

fn fields(texts: Vec<String>) -> Vec<Vec<u8>> {
    texts.into_iter().map(String::into_bytes).collect()
}

/// What to do with a line that is about to be saved: `ok`, `drop`, or `mark`,
/// the number for the first variable that is new, and the pieces of the line:
/// text, secret, text, secret, text. In the place of each secret goes the name
/// of its variable. `known` are those the shell already has one for.
pub fn history(
    text: &str,
    known: &[String],
    shell: &Shell,
    disk: &nosh_core::disk::Disk,
    settings: &Engage,
) -> Vec<String> {
    let ok = || vec!["ok".to_owned()];
    if settings.secrets == Secrets::Keep {
        return ok();
    }
    let secrets = line::secrets(text, known, shell, disk, settings);
    if secrets.is_empty() {
        return ok();
    }
    if settings.secrets == Secrets::Drop {
        return vec!["drop".to_owned()];
    }
    let mut new: Vec<&str> = secrets
        .iter()
        .map(|s| s.value.as_str())
        .filter(|v| !known.iter().any(|k| k == v))
        .collect();
    new.sort_unstable();
    new.dedup();
    let first = if new.is_empty() {
        0
    } else {
        number::take(new.len())
    };
    let mut out = vec!["mark".to_owned(), first.to_string()];
    // No text has a NUL: zsh cannot type one.
    let marked = redact::mark(text, &secrets, |_| "\0".to_owned());
    let mut pieces = marked.split('\0');
    out.extend(pieces.next().map(str::to_owned));
    for (secret, piece) in secrets.into_iter().zip(pieces) {
        out.push(secret.value);
        out.push(piece.to_owned());
    }
    out
}

/// `log-start`: engagement, start, shell, folder, target, line. `log-end` has
/// two more at the end: what it took, and its status.
fn write_down(call: &Call<'_>) -> Option<()> {
    let settings = &call.session.config().engage;
    let folder: PathBuf = {
        let name = call.text(0);
        let all = Folder::find(settings)?;
        (good_name(&name) && all.exists(&name)).then(|| all.of(&name))?
    };
    let (shell, dir, target) = (call.text(2), call.text(3), call.text(4));
    let start = Start {
        started: Stamp::epoch(&call.text(1))?,
        shell: &shell,
        dir: &dir,
        target: &target,
    };
    let command = || {
        let text = call.text(5);
        let text = line::without_keep(text.trim_end());
        if text.is_empty() || line::own(text) {
            return None;
        }
        let shared = &call.session.shared;
        Some(line::for_log(
            text,
            &call.session.shell(),
            &shared.disk,
            settings,
        ))
    };
    if call.kind == "log-start" {
        log::start(&folder, &start, &command()?).ok()?;
        return Some(());
    }
    let took = call.text(6).replace(',', ".").parse::<f64>().ok();
    let took = took.and_then(|t| Duration::try_from_secs_f64(t).ok());
    log::finish(&folder, &start, took, call.text(7).parse().ok(), command).ok()
}
