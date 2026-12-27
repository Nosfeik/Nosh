//! The requests of the daemon: `complete`, `template` and `specs`.

use crate::request::Request;
use crate::world::Machine;
use crate::{fill, offer};
use nosh_core::{Call, Reply, Service};
use nosh_line::prefix;
use nosh_spec::{Lang, Template, names, search, template};

#[derive(Default)]
pub struct CompleteService;

impl Service for CompleteService {
    fn kinds(&self) -> &'static [&'static str] {
        &["complete", "template", "specs"]
    }

    fn call(&self, call: Call<'_>) -> Reply {
        let texts = |fields: Vec<String>| {
            Reply::Fields(fields.into_iter().map(String::into_bytes).collect())
        };
        match call.kind {
            "complete" => {
                let request = Request::read(call.fields);
                Reply::Fields(offer(&request, &Machine(call.session)).fields())
            }
            // The commands it can complete, the colors of the lists (the name,
            // its description, and the one that is chosen), and the commands
            // that run another, for those zsh knows nothing of; and the color
            // of a folder.
            "specs" => {
                let theme = call.session.theme();
                let color = |kind: &str| {
                    let escape = theme.sgr(kind);
                    escape
                        .trim_start_matches("\x1b[")
                        .trim_end_matches('m')
                        .to_owned()
                };
                texts(vec![
                    names().collect::<Vec<_>>().join("\0"),
                    // A list is read down: its names are plain.
                    color("path.new"),
                    color("key"),
                    color("placeholder"),
                    theme.zsh("placeholder"),
                    prefix::names().collect::<Vec<_>>().join("\0"),
                    color("path"),
                ])
            }
            // `find` and some words, or `fill` and an id.
            "template" => {
                let words = call.text(1);
                if call.text(0) == "find" {
                    return texts(listing(&search(&words), Lang::named(&call.text(2))));
                }
                let Some(template) = template(&words) else {
                    return Reply::Error("no such template".to_owned());
                };
                let mut request = Request::read(&[]);
                let list: Vec<String> = call.text(2).split('\0').map(str::to_owned).collect();
                request.vars = crate::request::vars(&list);
                let filled = fill(template, &request, &Machine(call.session));
                let wide = call.session.shell().multibyte;
                texts(place(&filled, wide))
            }
            _ => Reply::Error("unknown".to_owned()),
        }
    }
}

/// Ids, descriptions and command lines, each list joined with NUL.
fn listing(found: &[&Template], lang: nosh_spec::Lang) -> Vec<String> {
    let join = |of: &dyn Fn(&Template) -> &str| {
        let list: Vec<&str> = found.iter().map(|t| of(t)).collect();
        list.join("\0")
    };
    vec![
        join(&|t| t.id),
        join(&|t| t.text.get(lang)),
        join(&|t| t.line),
    ]
}

/// The line, and `start end full same label` for each hole, counted from zero in the
/// units of the shell.
fn place(filled: &crate::Filled, wide: bool) -> Vec<String> {
    let count = |at: usize| {
        if wide {
            filled.line[..at].chars().count()
        } else {
            at
        }
    };
    let holes: Vec<String> = filled
        .holes
        .iter()
        .map(|h| {
            let full = u8::from(h.full);
            let (start, end) = (count(h.start), count(h.end));
            format!("{start} {end} {full} {} {}", h.same, h.label)
        })
        .collect();
    vec![filled.line.clone(), holes.join("\n")]
}
