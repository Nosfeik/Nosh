//! What the screen is drawn with, around the prompt: only signs that are known
//! to be seen.

use nosh_config::Token;
use nosh_preview::Preview;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Letters {
    Nerd,
    Unicode,
    Ascii,
}

pub struct Pen<'a> {
    pub preview: &'a Preview,
    pub letters: Letters,
}

impl Pen<'_> {
    pub fn ink(&self, text: &str, token: Token) -> String {
        self.preview.ink(text, token, false)
    }

    pub fn bold(&self, text: &str, token: Token) -> String {
        self.preview.ink(text, token, true)
    }

    pub fn sign<'t>(&self, unicode: &'t str, ascii: &'t str) -> &'t str {
        if self.letters == Letters::Ascii {
            ascii
        } else {
            unicode
        }
    }

    /// Without accents where there are only the letters of ASCII.
    pub fn plain(&self, text: &str) -> String {
        if self.letters != Letters::Ascii {
            return text.to_owned();
        }
        let letter = |c: char| match c {
            'á' => Some('a'),
            'Á' => Some('A'),
            'é' => Some('e'),
            'í' => Some('i'),
            'Í' => Some('I'),
            'ó' => Some('o'),
            'ú' => Some('u'),
            'ñ' => Some('n'),
            c => c.is_ascii().then_some(c),
        };
        text.chars().filter_map(letter).collect()
    }

    pub fn bar(&self, here: bool) -> String {
        if here {
            self.ink(self.sign("▌", "|"), Token::Accent)
        } else {
            " ".to_owned()
        }
    }
}

/// Without the escape sequences.
pub fn strip(ansi: &str) -> String {
    let mut parts = ansi.split('\x1b');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |all, part| {
        all + part.split_once('m').map_or("", |p| p.1)
    })
}

/// A row with some of its cells underlined, over the colors they have.
pub fn underline(row: &str, cells: &Range<usize>) -> String {
    const ON: &str = "\x1b[4m";
    let mut out = String::new();
    let mut at = 0;
    let mut chars = row.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            out.push(c);
            for c in chars.by_ref() {
                out.push(c);
                if c == 'm' {
                    break;
                }
            }
            // Each color starts from nothing.
            if at > cells.start && at < cells.end {
                out.push_str(ON);
            }
            continue;
        }
        let wide = nosh_prompt::text::width(c.encode_utf8(&mut [0; 4]));
        if at == cells.start && wide > 0 {
            out.push_str(ON);
        }
        if at == cells.end && wide > 0 {
            out.push_str("\x1b[24m");
        }
        out.push(c);
        at += wide;
    }
    out
}

/// As much of a row as fits, with the colors it has.
fn fit(row: &str, columns: usize) -> String {
    let mut out = String::new();
    let mut at = 0;
    let mut color = false;
    for c in row.chars() {
        // The colors go to the end, for the last one not to stay on.
        if c == '\x1b' || color {
            color = c != 'm';
            out.push(c);
            continue;
        }
        at += nosh_prompt::text::width(c.encode_utf8(&mut [0; 4]));
        if at <= columns {
            out.push(c);
        }
    }
    out
}

/// The rows that move, and which of them has to be seen; over them, the ones
/// that are always there.
#[derive(Default)]
pub struct Sheet {
    pub head: Vec<String>,
    pub rows: Vec<String>,
    pub here: Range<usize>,
}

impl Sheet {
    /// What is over and the keys are always there; in a terminal that is too
    /// short, between them the part where one is.
    pub fn cut(self, keys: String, columns: usize, most: usize) -> Vec<String> {
        let Self {
            mut head,
            rows,
            here,
        } = self;
        // The air goes first, and then the rest.
        while head.len() + 4 > most && !head.is_empty() {
            let air = head.iter().position(String::is_empty);
            head.remove(air.unwrap_or(0));
        }
        let mut all = head;
        let room = most.saturating_sub(all.len() + 2);
        if rows.len() <= room {
            all.extend(rows);
            all.push(String::new());
        } else {
            // With some air over the keys, where there is room for it.
            let air = usize::from(most >= 20);
            let room = most.saturating_sub(all.len() + 1 + air).max(1);
            // As little as is needed, and never past the end.
            let from = if here.end <= room {
                0
            } else {
                (here.end - room).min(here.start)
            };
            let from = from.min(rows.len().saturating_sub(room));
            all.extend(rows.into_iter().skip(from).take(room));
            all.extend((0..air).map(|_| String::new()));
        }
        all.push(keys);
        // The last ones are where one is.
        let extra = all.len().saturating_sub(most);
        all.drain(..extra);
        all.iter().map(|row| fit(row, columns)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn some_cells_are_underlined() {
        let row = "a \x1b[0;31mbc\x1b[0m d";
        assert_eq!(
            underline(row, &(2..4)),
            "a \x1b[0;31m\x1b[4mbc\x1b[0m\x1b[24m d"
        );
        let two = "\x1b[0;31mab\x1b[0;32mcd\x1b[0m";
        assert_eq!(
            underline(two, &(0..4)),
            "\x1b[0;31m\x1b[4mab\x1b[0;32m\x1b[4mcd\x1b[0m"
        );
        assert_eq!(strip(&underline(two, &(1..3))), "abcd");
        assert_eq!(fit(two, 3), "\x1b[0;31mab\x1b[0;32mc\x1b[0m");
        assert_eq!(fit("漢字", 3), "漢");
    }
}
