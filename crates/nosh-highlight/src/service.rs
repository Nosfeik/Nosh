//! The `highlight` request of the daemon.

use crate::{InScope, ShellWorld, paint, trim, zsh_lines};
use nosh_core::{Call, Reply, Service, Session};
use nosh_line::Options;
use nosh_spec::{Oracle, Specs};
use std::sync::Arc;
use std::time::Duration;

pub struct HighlightService {
    oracle: Arc<dyn Oracle>,
    in_scope: InScope,
}

impl HighlightService {
    /// `in_scope` tells the hosts of the engagement from the others.
    pub fn new(in_scope: InScope) -> Self {
        Self {
            oracle: Arc::new(Specs),
            in_scope,
        }
    }
}

struct Request {
    /// What was typed in the lines before this one (`PREBUFFER`), and it.
    text: String,
    skip: usize,
    cursor: usize,
}

impl Service for HighlightService {
    fn kinds(&self) -> &'static [&'static str] {
        &["highlight"]
    }

    /// Fields: the cursor (past the end when the line is done), the line, the
    /// lines before it (or nothing).
    /// Answer: the regions, and the variables to be told about.
    fn call(&self, call: Call<'_>) -> Reply {
        let characters = call.session.shell().multibyte;
        let before = decode(call.fields.get(2).map_or(&[][..], Vec::as_slice));
        let line = decode(call.fields.get(1).map_or(&[][..], Vec::as_slice));
        let cursor = call.number(0);
        let cursor = if characters {
            line.char_indices()
                .map(|(at, _)| at)
                .chain([line.len()])
                .nth(cursor)
        } else {
            Some(cursor).filter(|c| *c <= line.len())
        };
        let request = Request {
            skip: before.len(),
            cursor: cursor.map_or(usize::MAX, |c| before.len() + c),
            text: before + &line,
        };
        let (fields, waiting) = answer(&request, call.session, &*self.oracle, self.in_scope);
        if waiting {
            self.again(call.session, call.id, request);
        }
        Reply::Fields(fields)
    }
}

impl HighlightService {
    /// Paints the line again when the slow disk answers.
    fn again(&self, session: &Arc<Session>, id: u64, request: Request) {
        let (session, oracle, in_scope) = (session.clone(), self.oracle.clone(), self.in_scope);
        let _ = std::thread::Builder::new()
            .name("repaint".to_owned())
            .stack_size(512 * 1024)
            .spawn(move || {
                if !session.shared.disk.settle(Duration::from_secs(5))
                    || session.superseded("highlight", id)
                {
                    return;
                }
                let (fields, _) = answer(&request, &session, &*oracle, in_scope);
                if !session.superseded("highlight", id) {
                    session.send("highlight", id, &fields);
                }
            });
    }
}

fn answer(
    request: &Request,
    session: &Session,
    oracle: &dyn Oracle,
    in_scope: InScope,
) -> (Vec<Vec<u8>>, bool) {
    let theme = session.theme();
    let shell = session.shell();
    let options = Options {
        comments: shell.options.contains("interactivecomments"),
        history: shell.options.contains("banghist"),
    };
    let script = nosh_line::parse_with(&request.text, options, &shell.aliases);
    let world = ShellWorld::new(&shell, &session.shared, in_scope);
    let painted = paint(&request.text, request.cursor, &script, &world, oracle);
    let regions = trim(painted.regions, request.text.len(), request.cursor);
    let lines = zsh_lines(
        &request.text,
        &regions,
        &theme,
        request.skip,
        shell.multibyte,
    );
    let names = painted.unknown_vars.join(" ");
    (
        vec![lines.into_bytes(), names.into_bytes()],
        world.waiting(),
    )
}

/// Bytes that are no UTF-8 become one character each, as the line editor
/// shows them, so that the positions still match.
fn decode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        out.push_str(chunk.valid());
        out.extend(chunk.invalid().iter().map(|_| '?'));
    }
    out
}
