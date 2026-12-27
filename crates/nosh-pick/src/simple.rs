//! The lists that are read once: the history of the shell, the targets, the
//! templates, and whatever comes through a pipe.

use crate::engine::Desk;
use crate::list::{Feed, List};
use crate::source::{Answer, Describe, Item, Listed, Show, Source};
use crate::words::{self, date, moment};
use nosh_spec::templates;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read};
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};

/// A list, and how each of its lines is seen.
pub struct Simple {
    pub list: Arc<List>,
    describe: Arc<Describe>,
}

impl Source for Simple {
    fn search(
        &self,
        typed: &str,
        last: Option<&Arc<dyn Answer>>,
        stop: &(dyn Fn() -> bool + Sync),
    ) -> Option<Arc<dyn Answer>> {
        Listed::search(&self.list, &self.describe, typed, last, stop)
    }

    fn busy(&self) -> bool {
        !self.list.done()
    }

    fn turn(&self) -> bool {
        self.list.as_it_came.fetch_xor(true, Ordering::Relaxed);
        true
    }
}

/// Between equals the shorter goes first, unless they come in an order that
/// says something (`in_order`).
fn simple(describe: impl Fn(usize, String, Vec<u8>) -> Item + Send + Sync + 'static) -> Simple {
    Simple {
        list: Arc::new(List::short_first()),
        describe: Arc::new(describe),
    }
}

impl Simple {
    fn in_order(self) -> Self {
        Self {
            list: Arc::default(),
            ..self
        }
    }
}

/// Fills a list from a thread of its own.
fn fill(source: &Simple, desk: &Arc<Desk>, work: impl FnOnce(&mut Feed<'_>) + Send + 'static) {
    let (list, desk) = (source.list.clone(), desk.clone());
    let _ = std::thread::Builder::new().spawn(move || {
        work(&mut Feed::new(list, move || desk.news()));
    });
}

/// The lines of a pipe, as they come.
pub fn lines(input: impl Read + Send + 'static, desk: &Arc<Desk>, end: u8) -> Simple {
    let source = simple(|_, text, data| Item {
        value: if data.is_empty() {
            text.clone().into_bytes()
        } else {
            data
        },
        text,
        ..Item::default()
    });
    fill(&source, desk, move |feed| {
        each(input, end, feed, |feed, line| {
            let text = String::from_utf8_lossy(line);
            // What is not text goes back as it came.
            let raw = if matches!(text, std::borrow::Cow::Owned(_)) {
                line
            } else {
                b""
            };
            feed.push(&text, raw);
        });
    });
    source
}

/// Reads the pieces of something, showing what there is before each wait.
fn each(
    input: impl Read,
    end: u8,
    feed: &mut Feed<'_>,
    mut take: impl FnMut(&mut Feed<'_>, &[u8]),
) {
    let mut input = BufReader::with_capacity(256 * 1024, input);
    let mut line = Vec::new();
    loop {
        if input.buffer().is_empty() {
            feed.flush();
        }
        line.clear();
        match input.read_until(end, &mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {
                if line.last() == Some(&end) {
                    line.pop();
                }
                take(feed, &line);
            }
        }
    }
}

/// A number for a line of the history, to know it again without keeping it.
pub fn mark(line: &str) -> u64 {
    let line = line.replace('\n', "\\n").replace('\t', "\\t");
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in line.bytes() {
        hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// In which folder each line ran, as far as it is known.
pub type Folders = Arc<Mutex<HashMap<u64, String>>>;

/// The history as `fc -rl -t '%s' 1` gives it: number, date and line, the
/// last first. What is chosen is given back by its number.
pub fn history(
    input: impl Read + Send + 'static,
    desk: &Arc<Desk>,
    folders: Folders,
    home: &str,
) -> Simple {
    let now = words::now();
    let home = home.to_owned();
    let short = move |path: &str| match path.strip_prefix(home.as_str()) {
        Some("") => "~".to_owned(),
        Some(rest) if rest.starts_with('/') && home.len() > 1 => format!("~{rest}"),
        _ => path.to_owned(),
    };
    let source = simple(move |_, text, data| {
        let field = |at: usize| {
            data.get(at..at + 8)
                .and_then(|b| b.try_into().ok())
                .map_or(0, i64::from_ne_bytes)
        };
        let (number, when) = (field(0), field(8));
        let folder = {
            let folders = folders.lock().unwrap_or_else(PoisonError::into_inner);
            folders
                .get(&mark(&text))
                .map(|f| short(f))
                .unwrap_or_default()
        };
        let some = when > 0;
        Item {
            value: number.to_string().into_bytes(),
            notes: vec![if some { date(when, now) } else { String::new() }],
            show: Show::Command(
                vec![if some { moment(when) } else { String::new() }, folder],
                text.replace("\\n", "\n"),
            ),
            text,
            ..Item::default()
        }
    });
    let source = source.in_order();
    fill(&source, desk, move |feed| {
        let mut seen = HashSet::new();
        each(input, b'\n', feed, |feed, line| {
            let line = String::from_utf8_lossy(line);
            let Some((number, when, text)) = entry(&line) else {
                return;
            };
            if seen.insert(mark(text)) {
                let mut data = number.to_ne_bytes().to_vec();
                data.extend_from_slice(&when.to_ne_bytes());
                feed.push(text, &data);
            }
        });
    });
    source
}

/// ` 1234* 1766790000  nmap 10.10.10.5`
fn entry(line: &str) -> Option<(i64, i64, &str)> {
    let (number, rest) = line.trim_start().split_once([' ', '*'])?;
    let (when, text) = rest.trim_start_matches([' ', '*']).split_once("  ")?;
    let text = text.trim_end();
    (!text.is_empty()).then_some((number.parse().ok()?, when.trim().parse().unwrap_or(0), text))
}

/// The targets of the engagement, as `$NOSH_TARGETS` has them: one in each
/// line. The one that is set is marked.
pub fn targets(all: &str, now: &str, desk: &Arc<Desk>) -> Simple {
    let current = now.to_owned();
    let source = simple(move |_, text, _| Item {
        value: text.clone().into_bytes(),
        notes: vec![if text == current {
            "$TARGET".to_owned()
        } else {
            String::new()
        }],
        theirs: true,
        text,
        ..Item::default()
    });
    let mut lines: Vec<String> = Vec::new();
    for line in [now].into_iter().chain(all.lines()).map(str::trim) {
        if !line.is_empty() && !lines.iter().any(|l| l == line) {
            lines.push(line.to_owned());
        }
    }
    fill(&source, desk, move |feed| {
        lines.iter().for_each(|line| feed.push(line, b""))
    });
    source
}

/// The command lines with holes that come with the tools.
pub fn templates_of(desk: &Arc<Desk>, tool: Option<String>) -> Simple {
    let source = simple(|_, text, data| {
        let at = data.try_into().map_or(0, u32::from_ne_bytes) as usize;
        let Some(template) = templates().get(at) else {
            return Item::default();
        };
        Item {
            value: template.id.as_bytes().to_vec(),
            notes: vec![template.category.to_owned()],
            show: Show::Template(at),
            text,
            ..Item::default()
        }
    });
    let source = source.in_order();
    fill(&source, desk, move |feed| {
        for (at, template) in templates().iter().enumerate() {
            if tool.as_ref().is_none_or(|t| t == template.tool) {
                let text = format!("{}  {}", template.tool, template.text.get(words::lang()));
                feed.push(&text, &u32::try_from(at).unwrap_or(0).to_ne_bytes());
            }
        }
    });
    source
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(source: &Simple, typed: &str) -> Vec<Item> {
        while source.busy() {
            std::thread::yield_now();
        }
        let answer = source.search(typed, None, &|| false).unwrap();
        (0..answer.total())
            .map(|at| answer.item(at).unwrap())
            .collect()
    }

    fn texts(items: &[Item]) -> Vec<&str> {
        items.iter().map(|i| i.text.as_str()).collect()
    }

    #[test]
    fn the_history_has_no_line_twice() {
        let input = "\
 1003  1766790300  nmap -sV 10.10.10.5
 1002* 1766790200  echo 'a\\nb'
 1001  1766790100  nmap -sV 10.10.10.5
  999  1766790000  ls
bad line
";
        let folders: Folders = Arc::default();
        folders
            .lock()
            .unwrap()
            .insert(mark("echo 'a\nb'"), "/home/x/scans".to_owned());
        let source = history(input.as_bytes(), &Arc::default(), folders, "/home/x");
        let items = all(&source, "");
        assert_eq!(texts(&items), ["nmap -sV 10.10.10.5", "echo 'a\\nb'", "ls"]);
        assert_eq!(items[0].value, b"1003");
        let Show::Command(facts, body) = &items[1].show else {
            panic!()
        };
        assert_eq!(
            (facts[1].as_str(), body.as_str()),
            ("~/scans", "echo 'a\nb'")
        );
        // The last one first, when they match the same.
        assert_eq!(texts(&all(&source, "s")).len(), 2);
    }

    #[test]
    fn the_target_that_is_set_goes_first() {
        let source = targets(
            "10.10.10.5\ndc01.corp.local\n\n10.10.10.5\n",
            "dc01.corp.local",
            &Arc::default(),
        );
        let items = all(&source, "");
        assert_eq!(texts(&items), ["dc01.corp.local", "10.10.10.5"]);
        assert_eq!(items[0].notes, ["$TARGET"]);
        assert!(items[1].theirs);
    }

    #[test]
    fn templates_are_found_by_what_they_do() {
        let source = templates_of(&Arc::default(), None);
        let items = all(&source, "nmap udp");
        assert!(!items.is_empty());
        assert!(items[0].text.starts_with("nmap"), "{}", items[0].text);
        assert!(nosh_spec::template(std::str::from_utf8(&items[0].value).unwrap()).is_some());
    }

    #[test]
    fn a_pipe_gives_back_what_it_brought() {
        let source = lines(&b"uno\ndos\xff\ntres"[..], &Arc::default(), b'\n');
        let items = all(&source, "");
        assert_eq!(texts(&items), ["uno", "dos\u{fffd}", "tres"]);
        assert_eq!(items[1].value, b"dos\xff");
    }
}
