//! What the shell asks, and the words without their quotes.

use nosh_line::{Cooked, NoAliases, Options};
use nosh_spec::Lang;
use std::collections::BTreeMap;

/// A word to complete, as zsh sees it: its own idea of the command line, with
/// the aliases and `sudo` already out of the way.
#[derive(Debug, Clone, Default)]
pub struct Request {
    pub lang: Lang,
    /// The quote that is open, if one is; it is not in `typed`.
    pub quote: Option<char>,
    /// The word up to the cursor, as it is written.
    pub typed: String,
    /// The words before it, the command first, as they are written.
    pub before: Vec<String>,
    /// And those after it.
    pub after: Vec<String>,
    /// The variables of the session that are set. The value of a secret one
    /// is not told.
    pub vars: BTreeMap<String, Option<String>>,
}

impl Request {
    /// The fields of a `complete` frame: language, open quote, word, words
    /// before, words after, variables. The lists are joined with NUL.
    pub fn read(fields: &[Vec<u8>]) -> Self {
        let text = |at: usize| {
            fields
                .get(at)
                .map(|f| String::from_utf8_lossy(f).into_owned())
                .unwrap_or_default()
        };
        let list = |at: usize| -> Vec<String> {
            let text = text(at);
            if text.is_empty() {
                return Vec::new();
            }
            text.split('\0').map(str::to_owned).collect()
        };
        Self {
            lang: Lang::named(&text(0)),
            quote: text(1).chars().next(),
            typed: text(2),
            before: list(3),
            after: list(4),
            vars: vars(&list(5)),
        }
    }

    /// The first of these variables that is set, and its value.
    pub fn var(&self, names: &[&'static str]) -> Option<(&'static str, Option<&str>)> {
        names
            .iter()
            .find_map(|name| Some((*name, self.vars.get(*name)?.as_deref())))
    }
}

/// `NAME`, then `=value`, or nothing for one whose value is kept secret.
pub fn vars(list: &[String]) -> BTreeMap<String, Option<String>> {
    list.as_chunks()
        .0
        .iter()
        .map(|[name, value]| (name.clone(), value.strip_prefix('=').map(str::to_owned)))
        .collect()
}

/// The text a program would get from a word that is alone.
pub fn cook(word: &str) -> String {
    let plain = |c: char| c.is_alphanumeric() || "-_./:,=@%+".contains(c);
    if word.chars().all(plain) {
        return word.to_owned();
    }
    cooked(word).map_or_else(|| word.to_owned(), |c| c.text)
}

fn cooked(word: &str) -> Option<Cooked> {
    let options = Options {
        comments: false,
        history: false,
    };
    // After a command, so that `if` or `a=b` are words like any other.
    let line = format!(": {word}");
    let script = nosh_line::parse_with(&line, options, &NoAliases);
    let command = script.commands.first()?;
    let item = script.items.get(*command.args.first()?)?;
    let mut cooked = item.word()?.cook(&line);
    // One word, all of it.
    (command.args.len() == 1).then(|| {
        cooked.shift(2);
        cooked
    })
}

/// The word being typed.
pub struct Typed {
    pub text: String,
    cooked: Option<Cooked>,
    raw: String,
    quoted: bool,
}

impl Typed {
    pub fn new(request: &Request) -> Self {
        let raw = match request.quote {
            Some(quote) => format!("{quote}{}", request.typed),
            None => request.typed.clone(),
        };
        let cooked = cooked(&raw);
        Self {
            text: cooked
                .as_ref()
                .map_or_else(|| request.typed.clone(), |c| c.text.clone()),
            cooked,
            raw,
            quoted: request.quote.is_some(),
        }
    }

    /// How many characters of what is written come before byte `from` of the
    /// text: those are left as they are.
    pub fn skip(&self, from: usize) -> usize {
        if from == 0 {
            return 0;
        }
        let place = match &self.cooked {
            Some(cooked) if from >= self.text.len() => cooked
                .source(self.text.len().saturating_sub(1), self.text.len())
                .end
                .min(self.raw.len()),
            Some(cooked) => cooked.source(from, from + 1).start,
            None => from,
        };
        let written = self.raw.get(..place).unwrap_or(&self.raw);
        written.chars().count() - usize::from(self.quoted)
    }
}
