//! The pieces of a painted line.

use nosh_config::Theme;
use nosh_line::Span;
use std::fmt::Write;

/// The name of a kind, as in `nosh_config::KINDS`.
pub type Kind = &'static str;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub span: Span,
    pub kind: Kind,
}

/// A coat of paint over the line: one kind per byte, the last one wins.
#[derive(Debug, Clone)]
pub struct Regions {
    /// 0 is unpainted; the rest, one more than the place in `kinds`.
    cells: Vec<u8>,
    kinds: Vec<Kind>,
}

impl Regions {
    pub fn new(length: usize) -> Self {
        Self {
            cells: vec![0; length],
            kinds: Vec::new(),
        }
    }

    pub fn paint(&mut self, span: Span, kind: Kind) {
        // The same name is nearly always the very same bytes, and looking at
        // where they are is much faster than reading them.
        let same = |k: &Kind| std::ptr::eq(k.as_ptr(), kind.as_ptr()) && k.len() == kind.len();
        let known = self.kinds.iter().position(same);
        let number = match known.or_else(|| self.kinds.iter().position(|k| *k == kind)) {
            Some(at) => at,
            None if self.kinds.len() < 254 => {
                self.kinds.push(kind);
                self.kinds.len() - 1
            }
            None => return,
        };
        let end = span.end.min(self.cells.len());
        if let Some(cells) = self.cells.get_mut(span.start.min(end)..end) {
            cells.fill(number as u8 + 1);
        }
    }

    /// Back to nothing: what is inside a `$(...)` starts clean.
    pub fn clear(&mut self, span: Span) {
        let end = span.end.min(self.cells.len());
        if let Some(cells) = self.cells.get_mut(span.start.min(end)..end) {
            cells.fill(0);
        }
    }

    /// The kind a byte has now.
    pub fn at(&self, at: usize) -> Option<Kind> {
        let cell = self.cells.get(at)?.checked_sub(1)?;
        self.kinds.get(usize::from(cell)).copied()
    }

    /// The painted pieces in order, none over another.
    pub fn list(&self) -> Vec<Region> {
        let mut list: Vec<Region> = Vec::new();
        for (at, cell) in self.cells.iter().enumerate() {
            let Some(kind) = cell
                .checked_sub(1)
                .and_then(|c| self.kinds.get(usize::from(c)))
            else {
                continue;
            };
            match list.last_mut() {
                Some(last) if last.span.end == at && last.kind == *kind => last.span.end = at + 1,
                _ => list.push(Region {
                    span: Span::new(at, at + 1),
                    kind,
                }),
            }
        }
        list
    }
}

/// What zsh can take without being felt: each time it draws, it goes through
/// every region for every letter. Two million of those steps are one
/// millisecond; a line of 2,000 letters never gets near.
const STEPS: usize = 2_000_000;

/// Leaves out of a line that is too long what matters least: first the signs,
/// then what is far from the cursor.
pub fn trim(regions: Vec<Region>, length: usize, cursor: usize) -> Vec<Region> {
    let most = (STEPS / length.max(1)).max(64);
    if regions.len() <= most {
        return regions;
    }
    let matters = |kind: Kind| {
        ![
            "string",
            "url.",
            "option",
            "assign",
            "separator",
            "redirect",
        ]
        .iter()
        .any(|dull| kind.starts_with(dull))
            || kind.ends_with("unknown")
            || kind.ends_with("unclosed")
    };
    let mut kept: Vec<Region> = regions.into_iter().filter(|r| matters(r.kind)).collect();
    if kept.len() > most {
        let cursor = cursor.min(length);
        kept.sort_by_key(|r| r.span.start.abs_diff(cursor));
        kept.truncate(most);
        kept.sort_by_key(|r| r.span.start);
    }
    kept
}

/// The regions as lines for `region_highlight`: `start end style memo=nosh`.
///
/// `skip` bytes at the start (what was typed in the lines before this one)
/// are left out. zsh counts characters, or bytes in a locale without them.
pub fn zsh_lines(
    line: &str,
    regions: &[Region],
    theme: &Theme,
    skip: usize,
    characters: bool,
) -> String {
    let mut out = String::with_capacity(regions.len() * 40);
    // There are a few kinds in a line, and many pieces of each.
    let mut styles: Vec<(Kind, String)> = Vec::new();
    let (mut byte, mut count) = (skip, 0);
    let mut position = |to: usize| {
        if characters {
            count += line.get(byte..to).map_or(0, |t| t.chars().count());
        } else {
            count += to - byte;
        }
        byte = to;
        count
    };
    // Neighbors that look the same are one region for zsh, also over blanks
    // where a blank shows nothing: each redraw of zsh costs as many steps as
    // letters times regions.
    let mut open: Option<(usize, usize, usize)> = None;
    let mut end_byte = skip;
    let mut write = |piece: Option<(usize, usize, usize)>, styles: &[(Kind, String)]| {
        if let Some((start, end, style)) = piece {
            let style = styles.get(style).map_or("none", |(_, s)| s);
            let _ = writeln!(out, "{start} {end} {style} memo=nosh");
        }
    };
    for region in regions.iter().filter(|r| r.span.end > skip) {
        let number = match styles.iter().position(|(kind, _)| *kind == region.kind) {
            Some(number) => number,
            None => {
                let style = if theme.is_plain(region.kind) {
                    "none".to_owned()
                } else {
                    theme.zsh(region.kind)
                };
                styles.push((region.kind, style));
                styles.len() - 1
            }
        };
        let style = &styles[number].1;
        let start = position(region.span.start.max(skip));
        let end = position(region.span.end);
        let gap = line.get(end_byte..region.span.start).unwrap_or_default();
        end_byte = region.span.end;
        let seen = ["bg=", "underline", "standout"]
            .iter()
            .any(|s| style.contains(s));
        let joined = gap.is_empty() || (!seen && gap.bytes().all(|b| b == b' '));
        match &mut open {
            Some((_, last, same)) if joined && styles[*same].1 == *style => *last = end,
            _ => {
                write(open.take(), &styles);
                if style != "none" {
                    open = Some((start, end, number));
                }
            }
        }
    }
    write(open, &styles);
    out.truncate(out.trim_end().len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use nosh_config::{Config, Depth, Mode};

    #[test]
    fn the_last_coat_is_the_one_seen() {
        let mut regions = Regions::new(10);
        regions.paint(Span::new(0, 10), "string");
        regions.paint(Span::new(3, 5), "var");
        regions.paint(Span::new(9, 99), "escape");
        let got: Vec<_> = regions
            .list()
            .iter()
            .map(|r| (r.span.start, r.span.end, r.kind))
            .collect();
        assert_eq!(
            got,
            [
                (0, 3, "string"),
                (3, 5, "var"),
                (5, 9, "string"),
                (9, 10, "escape")
            ]
        );
    }

    #[test]
    fn a_line_that_is_too_long_keeps_what_matters() {
        let region = |at: usize, kind| Region {
            span: Span::new(at * 4, at * 4 + 2),
            kind,
        };
        let short: Vec<Region> = (0..500).map(|at| region(at, "option")).collect();
        assert_eq!(trim(short.clone(), 2000, 0), short);
        let long: Vec<Region> = (0..5000)
            .map(|at| region(at, if at % 100 == 0 { "ip" } else { "option" }))
            .collect();
        let kept = trim(long, 20_000, 0);
        assert_eq!(kept.len(), 50);
        assert!(kept.iter().all(|r| r.kind == "ip"));
        let many: Vec<Region> = (0..5000).map(|at| region(at, "ip")).collect();
        let kept = trim(many, 20_000, usize::MAX);
        assert_eq!(kept.len(), 100);
        assert_eq!(kept.last().map(|r| r.span.start), Some(4999 * 4));
    }

    #[test]
    fn zsh_gets_characters_or_bytes() {
        let theme = Theme::new(&Config::default(), Mode::Ansi, Depth::True);
        let line = "ñandú $x";
        let region = |start, end, kind| Region {
            span: Span::new(start, end),
            kind,
        };
        let regions = [region(0, 7, "function"), region(8, 10, "var")];
        assert_eq!(
            zsh_lines(line, &regions, &theme, 0, true),
            "0 5 fg=4,bold memo=nosh\n6 8 fg=3 memo=nosh"
        );
        assert_eq!(
            zsh_lines(line, &regions, &theme, 0, false),
            "0 7 fg=4,bold memo=nosh\n8 10 fg=3 memo=nosh"
        );
        // Only the second line of two is on the screen.
        assert_eq!(
            zsh_lines(
                "a\nbc",
                &[region(0, 1, "var"), region(2, 4, "var")],
                &theme,
                2,
                true
            ),
            "0 2 fg=3 memo=nosh"
        );
        // Touching and alike: one.
        assert_eq!(
            zsh_lines(
                "abcd",
                &[region(0, 2, "command.alias"), region(2, 4, "function")],
                &theme,
                0,
                true
            ),
            "0 4 fg=4,bold memo=nosh"
        );
        // A blank between two alike shows nothing, unless it is underlined.
        let two = |kind| [region(0, 2, kind), region(3, 5, kind)];
        assert_eq!(
            zsh_lines("-a -b", &two("option"), &theme, 0, true),
            "0 5 fg=6 memo=nosh"
        );
        assert_eq!(
            zsh_lines("no no", &two("command.unknown"), &theme, 0, true),
            "0 2 fg=1,underline memo=nosh\n3 5 fg=1,underline memo=nosh"
        );
        assert_eq!(
            zsh_lines("-a\n-b", &two("option"), &theme, 0, true),
            "0 2 fg=6 memo=nosh\n3 5 fg=6 memo=nosh"
        );
    }
}
