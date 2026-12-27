//! Lines of the picker: pieces of text with their colors, cut to fit.

use nosh_config::{Depth, Palette, Style};
use unicode_width::UnicodeWidthChar;

/// The colors of the design, by what they are for here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Ink {
    /// The line the ghost is on.
    Here,
    /// What there is to choose from.
    Text,
    /// Folders, numbers, dates.
    Dim,
    Faint,
    /// Letters that were typed.
    Match,
    /// The ghost, and the dots of what is chosen.
    Ghost,
    Prompt,
    Typed,
    Chip,
    /// Theirs: a target.
    Target,
    /// The line between the list and the preview.
    Rule,
    Title,
    Error,
    /// The colors of a command line, which come from who paints them.
    Own(Style),
}

impl Ink {
    fn style(self, palette: &Palette) -> Style {
        let text = match self {
            Self::Own(style) => return style,
            Self::Here | Self::Title => "text bold",
            Self::Text => "soft",
            Self::Dim => "dim",
            Self::Faint => "faint",
            Self::Match => "mine bold",
            Self::Ghost => "accent",
            Self::Prompt => "mine",
            Self::Typed => "text",
            Self::Chip => "text bg=box",
            Self::Target => "accent bold",
            Self::Rule => "box",
            Self::Error => "error bold",
        };
        Style::parse(text, palette).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Line {
    pub spans: Vec<(Ink, String)>,
    pub width: usize,
}

impl Line {
    pub fn push(&mut self, ink: Ink, text: &str) {
        for c in text.chars() {
            self.letter(ink, c);
        }
    }

    /// One letter; one that would do something to the terminal is drawn as
    /// its picture, since names and files can have any.
    pub fn letter(&mut self, ink: Ink, c: char) {
        let c = tame(c);
        match self.spans.last_mut() {
            Some((last, text)) if *last == ink => text.push(c),
            _ => self.spans.push((ink, c.to_string())),
        }
        self.width += width(c);
    }

    /// Blanks up to a column.
    pub fn fill(&mut self, column: usize) {
        let missing = column.saturating_sub(self.width);
        if missing > 0 {
            self.push(Ink::Faint, &" ".repeat(missing));
        }
    }

    /// As much of the text as fits.
    pub fn fit(&mut self, ink: Ink, text: &str, room: usize) {
        self.push(ink, &cut(text, room));
    }

    pub fn append(&mut self, other: Self) {
        self.width += other.width;
        self.spans.extend(other.spans);
    }

    pub fn paint(&self, palette: &Palette, depth: Depth, out: &mut String) {
        for (ink, text) in &self.spans {
            let blank = text.chars().all(|c| c == ' ');
            if !blank || *ink == Ink::Chip {
                out.push_str(&ink.style(palette).sgr(depth));
                out.push_str(text);
            } else {
                out.push_str("\x1b[0m");
                out.push_str(text);
            }
        }
        out.push_str("\x1b[0m");
    }
}

/// Something that can be written as it is.
pub fn tame(c: char) -> char {
    match c {
        '\t' => ' ',
        '\0'..='\x1f' => char::from_u32(0x2400 + c as u32).unwrap_or('?'),
        '\x7f' => '\u{2421}',
        '\u{80}'..='\u{9f}' => '\u{fffd}',
        // They turn the rest of the line around, or are not seen at all.
        '\u{200b}'..='\u{200f}'
        | '\u{2028}'..='\u{202e}'
        | '\u{2060}'..='\u{2069}'
        | '\u{feff}' => '\u{fffd}',
        c => c,
    }
}

/// The columns it takes. A letter that goes on top of another takes none.
pub fn width(c: char) -> usize {
    c.width().unwrap_or(0)
}

pub fn wide(text: &str) -> usize {
    text.chars().map(|c| width(tame(c))).sum()
}

/// The start of a text, with `…` if it does not fit.
pub fn cut(text: &str, room: usize) -> String {
    if wide(text) <= room {
        return text.to_owned();
    }
    let mut out = String::new();
    let mut used = 0;
    for c in text.chars() {
        let size = width(tame(c));
        if used + size + 1 > room {
            break;
        }
        used += size;
        out.push(c);
    }
    if room > 0 {
        out.push('…');
    }
    out
}

/// A text cut to fit, some of it from the start and some from the end, so
/// that what matters is seen: `marks` first, and then from `name` on.
pub fn window(text: &str, marks: &[usize], name: usize, room: usize) -> Vec<(Option<usize>, char)> {
    let chars: Vec<char> = text.chars().collect();
    let widths: Vec<usize> = chars.iter().map(|c| width(tame(*c))).collect();
    let total: usize = widths.iter().sum();
    let whole = |from: usize, to: usize| (from..to).map(|at| (Some(at), chars[at]));
    if total <= room {
        return whole(0, chars.len()).collect();
    }
    if room < 2 {
        return Vec::new();
    }
    if name > 0
        && let Some(short) = shorten(&chars, &widths, marks, name, total, room)
    {
        return short;
    }
    // The last thing that has to be seen, with a little after it.
    let last = match marks.iter().max() {
        Some(mark) if name == 0 => mark + 4,
        None if name == 0 => 0,
        _ => chars.len(),
    };
    let last = last.min(chars.len());
    let until: usize = widths[..last].iter().sum();
    let mut from = 0;
    if until > room - usize::from(last < chars.len()) {
        // Room for a `…` at the start, and another at the end if it is cut.
        let least = until + 1 + usize::from(last < chars.len()) - room;
        let mut skipped = 0;
        while skipped < least && from < chars.len() {
            skipped += widths[from];
            from += 1;
        }
    }
    let mut out = Vec::new();
    let mut used = 0;
    if from > 0 {
        out.push((None, '…'));
        used = 1;
    }
    for at in from..chars.len() {
        let rest = usize::from(at + 1 < chars.len());
        if used + widths[at] + rest > room {
            out.push((None, '…'));
            break;
        }
        used += widths[at];
        out.push((Some(at), chars[at]));
    }
    out
}

/// A path with its folders cut to a letter, from the left and as few as are
/// needed, like the prompt does. One where something was typed stays whole.
/// `None` when not even so it fits.
fn shorten(
    chars: &[char],
    widths: &[usize],
    marks: &[usize],
    name: usize,
    total: usize,
    room: usize,
) -> Option<Vec<(Option<usize>, char)>> {
    let mut kept = vec![true; chars.len()];
    let mut left = total;
    let mut start = 0;
    while left > room && start < name {
        let end = start + chars[start..].iter().position(|c| *c == '/')?;
        let hidden = usize::from(chars.get(start) == Some(&'.'));
        let cut = start + hidden + 1;
        if cut < end && !marks.iter().any(|m| (start..end).contains(m)) {
            left -= widths[cut..end].iter().sum::<usize>();
            kept[cut..end].fill(false);
        }
        start = end + 1;
    }
    (left <= room).then(|| {
        let whole = chars.iter().enumerate().filter(|(at, _)| kept[*at]);
        whole.map(|(at, c)| (Some(at), *c)).collect()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(text: &str, marks: &[usize], name: usize, room: usize) -> String {
        window(text, marks, name, room)
            .iter()
            .map(|c| c.1)
            .collect()
    }

    #[test]
    fn what_matters_is_seen() {
        let path = "Discovery/Web-Content/raft-medium.txt";
        for (marks, name, room, want) in [
            (&[][..], 22, 40, "Discovery/Web-Content/raft-medium.txt"),
            (&[], 22, 30, "D/Web-Content/raft-medium.txt"),
            (&[], 22, 20, "D/W/raft-medium.txt"),
            (&[0], 22, 28, "Discovery/W/raft-medium.txt"),
            (&[23], 22, 16, "…raft-medium.txt"),
            (&[], 0, 12, "Discovery/W…"),
            (&[1], 0, 12, "Discovery/W…"),
            (&[14, 15], 0, 12, "…/Web-Conte…"),
            (&[36], 0, 12, "…-medium.txt"),
            (&[], 0, 1, ""),
        ] {
            let got = seen(path, marks, name, room);
            assert_eq!(got, want, "{marks:?} {name} {room}");
            assert!(wide(&got) <= room);
        }
        assert_eq!(seen("~/.local/share/x", &[], 15, 11), "~/.l/s/x");
        assert_eq!(seen("/usr/share/x", &[], 11, 8), "/u/s/x");
        assert_eq!(seen("日本語のテスト", &[], 0, 7), "日本語…");
        assert_eq!(cut("日本語", 5), "日本…");
        assert_eq!(cut("abc", 3), "abc");
        assert_eq!(cut("abcd", 3), "ab…");
    }

    #[test]
    fn nothing_that_moves_the_cursor_is_written() {
        let mut line = Line::default();
        line.push(Ink::Text, "a\x1b[31mb\nc\u{9b}d\u{202e}e\tf");
        let text = &line.spans[0].1;
        assert!(!text.chars().any(char::is_control), "{text:?}");
        assert_eq!(line.width, wide(text));
    }
}
