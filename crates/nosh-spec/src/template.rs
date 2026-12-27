//! Command lines with holes, ready to be filled.

use crate::pack::{Part, Unpack};
use crate::tool::{Kind, Text};
use std::sync::OnceLock;

#[derive(Debug, Clone)]
pub struct Template {
    /// Unique among all the tools.
    pub id: &'static str,
    pub tool: &'static str,
    /// The tool's.
    pub category: &'static str,
    pub tags: Vec<&'static str>,
    pub text: Text,
    /// The line, with its holes as `{url}`, `{wordlist:dirs}`, `{int=5000}`.
    pub line: &'static str,
}

/// Every template of every tool.
pub fn templates() -> &'static [Template] {
    static ALL: OnceLock<Vec<Template>> = OnceLock::new();
    ALL.get_or_init(|| {
        Unpack::part(Part::Templates).list(|from| Template {
            tool: from.text(),
            category: from.text(),
            id: from.text(),
            tags: from.strings(),
            text: from.both(),
            line: from.text(),
        })
    })
}

pub fn template(id: &str) -> Option<&'static Template> {
    templates().iter().find(|t| t.id == id)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Text(String),
    Hole(Hole),
}

/// `{kind:purpose#name=default}`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hole {
    pub kind: Kind,
    pub purpose: &'static str,
    pub name: &'static str,
    pub default: &'static str,
    /// All of it as it is written: the same text twice is the same value.
    pub source: &'static str,
}

impl Hole {
    fn read(source: &'static str) -> Option<Self> {
        let (head, default) = source.split_once('=').unwrap_or((source, ""));
        let (head, name) = head.split_once('#').unwrap_or((head, ""));
        let (kind, purpose) = head.split_once(':').unwrap_or((head, ""));
        Some(Self {
            kind: Kind::named(kind)?,
            purpose,
            name,
            default,
            source,
        })
    }

    /// What to write in the line while it is empty.
    pub fn label(self) -> &'static str {
        if self.name.is_empty() {
            self.kind.name()
        } else {
            self.name
        }
    }
}

impl Template {
    pub fn pieces(&self) -> Vec<Piece> {
        let mut pieces = Vec::new();
        let mut text = String::new();
        let mut rest = self.line;
        while let Some(at) = rest.find(['{', '}']) {
            text.push_str(&rest[..at]);
            let brace = &rest[at..=at];
            rest = &rest[at + 1..];
            if let Some(after) = rest.strip_prefix(brace) {
                text.push_str(brace);
                rest = after;
                continue;
            }
            let hole = rest
                .split_once('}')
                .filter(|_| brace == "{")
                .and_then(|(source, after)| Some((Hole::read(source)?, after)));
            if let Some((hole, after)) = hole {
                if !text.is_empty() {
                    pieces.push(Piece::Text(std::mem::take(&mut text)));
                }
                pieces.push(Piece::Hole(hole));
                rest = after;
            } else {
                text.push_str(brace);
            }
        }
        text.push_str(rest);
        if !text.is_empty() {
            pieces.push(Piece::Text(text));
        }
        pieces
    }
}

/// The templates that say every one of the words, in their tool, tags, id or
/// text, in either language and whatever the case and the accents. The best
/// first: by its tool, then its tags, then the rest.
pub fn search(words: &str) -> Vec<&'static Template> {
    let words: Vec<String> = words.split_whitespace().map(fold).collect();
    let mut found: Vec<(u32, &Template)> = templates()
        .iter()
        .filter_map(|template| {
            let mut score = 0;
            for word in &words {
                score += template.score(word)?;
            }
            Some((score, template))
        })
        .collect();
    found.sort_by_key(|(score, _)| *score);
    found.into_iter().map(|(_, template)| template).collect()
}

impl Template {
    fn score(&self, word: &str) -> Option<u32> {
        let tool = fold(self.tool);
        if tool == word {
            return Some(0);
        }
        if tool.starts_with(word) {
            return Some(1);
        }
        if self.tags.iter().any(|t| t.starts_with(word)) {
            return Some(2);
        }
        let words = [self.id, self.text.es, self.text.en, self.category];
        if words.iter().any(|w| fold(w).contains(word)) {
            return Some(3);
        }
        tool.contains(word).then_some(4)
    }
}

/// Lower case and without the accents of Spanish.
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' => 'a',
            'é' => 'e',
            'í' => 'i',
            'ó' => 'o',
            'ú' | 'ü' => 'u',
            'ñ' => 'n',
            c => c,
        })
        .collect()
}
