//! How well a text matches what was typed.
//!
//! The letters of a word have to be in the text in their order, and the best
//! way of placing them is looked for: at the start of words, after a `/`,
//! together, with few and short holes. Each thing is worth some points and
//! the sum orders the list; between equals, the shorter goes first.

use crate::fold::same;
use crate::query::{How, Query, Term};

const LETTER: i32 = 16;
/// A letter right after the one before it.
const TOGETHER: i32 = 6;
const HOLE: i32 = 4;
const HOLE_LONGER: i32 = 1;
/// The first letter of the word typed says more than the others.
const FIRST: i32 = 2;
/// Where the start of a word is: after a separator of folders, after another
/// sign, and at a capital or a number in the middle of a name.
const AFTER_SLASH: i32 = 10;
const AFTER_SIGN: i32 = 8;
const HUMP: i32 = 6;
/// In the last part of a path, which is its name.
const IN_NAME: i32 = 3;

const NONE: i32 = i32::MIN / 2;

/// Room to work in, kept from one text to the next.
#[derive(Default)]
pub struct Room {
    chars: Vec<char>,
    bonus: Vec<i32>,
    /// The best score with the letter of this row at each place, and the best
    /// with it at that place or before, less what the hole costs.
    here: Vec<i32>,
    past: Vec<i32>,
    here_last: Vec<i32>,
    past_last: Vec<i32>,
    /// How much the start of the run each letter is in was worth.
    run: Vec<i32>,
    run_last: Vec<i32>,
    /// For the marks: whether each cell came from the letter beside it.
    joined: Vec<bool>,
    held: Vec<bool>,
}

/// The letters are there, but scattered: it does not count as a match, though
/// with another letter it could.
pub const WEAK: i32 = -1;

/// The points of a text (or [`WEAK`]), or `None` when it does not match. With `marks`, the
/// places (in characters) of the letters that matched are added to it.
pub fn score(
    query: &Query,
    text: &str,
    room: &mut Room,
    marks: Option<&mut Vec<usize>>,
) -> Option<i32> {
    if text.is_ascii() {
        all(query, text.as_bytes(), room, marks)
    } else {
        let mut chars = std::mem::take(&mut room.chars);
        chars.clear();
        chars.extend(text.chars());
        let score = all(query, &chars, room, marks);
        room.chars = chars;
        score
    }
}

/// A byte of plain ASCII, or a character.
pub trait Letter: Copy {
    fn get(self) -> char;
    fn is(self, typed: char, case: bool) -> bool;
}

impl Letter for u8 {
    #[inline]
    fn get(self) -> char {
        char::from(self)
    }

    #[inline]
    fn is(self, typed: char, case: bool) -> bool {
        let b = if case {
            self
        } else {
            self.to_ascii_lowercase()
        };
        typed == char::from(b)
    }
}

impl Letter for char {
    #[inline]
    fn get(self) -> char {
        self
    }

    #[inline]
    fn is(self, typed: char, case: bool) -> bool {
        same(typed, self, case)
    }
}

fn all<T: Letter>(
    query: &Query,
    text: &[T],
    room: &mut Room,
    mut marks: Option<&mut Vec<usize>>,
) -> Option<i32> {
    let mut total = 0;
    let mut weak = false;
    let mut ready = false;
    let mut name = None;
    for term in &query.terms {
        let found = if term.how == How::Loose {
            let (from, to) = window(term, text)?;
            let start = *name.get_or_insert_with(|| name_start(text));
            let found = together(term, text, from, to, start);
            match found {
                Some((points, at)) => {
                    if let Some(marks) = &mut marks {
                        marks.extend(at..at + term.text.len());
                    }
                    Some(points)
                }
                None => {
                    if !ready {
                        worth(text, start, &mut room.bonus);
                        ready = true;
                    }
                    loose(term, text, from, to, room, marks.as_deref_mut())
                }
            }
        } else {
            exact(
                term,
                text,
                if term.negated {
                    None
                } else {
                    marks.as_deref_mut()
                },
            )
        };
        match (found, term.negated) {
            (Some(points), false) => {
                total += points;
                // Two letters are where they are; of three or more, some have
                // to be together or at the start of a word.
                let size = i32::try_from(term.text.len()).unwrap_or(i32::MAX);
                weak |= term.how == How::Loose && size > 2 && points <= size * (LETTER + 1);
            }
            (None, true) => {}
            _ => return None,
        }
    }
    Some(if weak { WEAK } else { total })
}

/// What a letter is worth for where it is.
fn place<T: Letter>(before: Option<T>, c: T) -> i32 {
    let Some(before) = before.map(Letter::get) else {
        return AFTER_SLASH;
    };
    let c = c.get();
    match before {
        '/' | ' ' => AFTER_SLASH,
        _ if !before.is_alphanumeric() => {
            if c.is_alphanumeric() {
                AFTER_SIGN
            } else {
                0
            }
        }
        _ if before.is_lowercase() && c.is_uppercase() => HUMP,
        _ if !before.is_numeric() && c.is_numeric() => HUMP,
        _ => 0,
    }
}

fn worth<T: Letter>(text: &[T], name: usize, bonus: &mut Vec<i32>) {
    bonus.clear();
    let mut before = None;
    for (at, c) in text.iter().enumerate() {
        let extra = if at >= name && name > 0 { IN_NAME } else { 0 };
        bonus.push(place(before, *c) + extra);
        before = Some(*c);
    }
}

/// Where the last part of a path starts: 0 when it is not a path.
fn name_start<T: Letter>(text: &[T]) -> usize {
    let body = match text.last() {
        Some(c) if c.get() == '/' => &text[..text.len() - 1],
        _ => text,
    };
    body.iter()
        .rposition(|c| c.get() == '/')
        .map_or(0, |at| at + 1)
}

/// The stretch of the text where the word can be, or `None` when its letters
/// are not there in that order.
fn window<T: Letter>(term: &Term, text: &[T]) -> Option<(usize, usize)> {
    let mut letters = term.text.iter();
    let mut wanted = *letters.next()?;
    let mut from = None;
    let mut last = 0;
    let mut whole = false;
    for (at, c) in text.iter().enumerate() {
        if c.is(wanted, term.case) {
            from.get_or_insert(at);
            last = at;
            match letters.next() {
                Some(next) => wanted = *next,
                None => {
                    whole = true;
                    break;
                }
            }
        }
    }
    if !whole {
        return None;
    }
    let end = *term.text.last()?;
    let to = text
        .iter()
        .rposition(|c| c.is(end, term.case))
        .unwrap_or(last);
    Some((from?, to.max(last) + 1))
}

/// The word all together at the start of one of the text, which is what is
/// nearly always meant: nothing else has to be tried then. For a single
/// letter, its best place.
fn together<T: Letter>(
    term: &Term,
    text: &[T],
    from: usize,
    to: usize,
    name: usize,
) -> Option<(i32, usize)> {
    let size = term.text.len();
    let first = *term.text.first()?;
    let mut best: Option<(i32, usize)> = None;
    for at in from..(to + 1).saturating_sub(size) {
        if !text[at].is(first, term.case) {
            continue;
        }
        let rest = text[at + 1..at + size].iter().zip(&term.text[1..]);
        if !rest.into_iter().all(|(c, typed)| c.is(*typed, term.case)) {
            continue;
        }
        let extra = if at >= name && name > 0 { IN_NAME } else { 0 };
        let bonus = place(at.checked_sub(1).map(|b| text[b]), text[at]) + extra;
        if best.is_none_or(|b| bonus > b.0) {
            best = Some((bonus, at));
        }
    }
    let (bonus, at) = best.filter(|b| size == 1 || b.0 >= AFTER_SIGN)?;
    let size = i32::try_from(size).unwrap_or(i32::MAX);
    let points = LETTER * size + bonus * FIRST + bonus.max(TOGETHER) * (size - 1);
    Some((points, at))
}

/// The best way of placing the letters, whatever it is.
fn loose<T: Letter>(
    term: &Term,
    text: &[T],
    from: usize,
    to: usize,
    room: &mut Room,
    marks: Option<&mut Vec<usize>>,
) -> Option<i32> {
    // A line of many thousands of letters is looked at only so far.
    let to = to.min(from + 4096);
    let wide = to - from;
    let text = &text[from..to];
    let keep = marks.is_some();
    for row in [
        &mut room.here,
        &mut room.past,
        &mut room.here_last,
        &mut room.past_last,
        &mut room.run,
        &mut room.run_last,
    ] {
        // What is in them is written before it is read.
        if row.len() < wide {
            row.resize(wide, NONE);
        }
    }
    if keep {
        for table in [&mut room.joined, &mut room.held] {
            table.clear();
            table.resize(wide * term.text.len(), false);
        }
    }
    for (row, letter) in term.text.iter().enumerate() {
        std::mem::swap(&mut room.here, &mut room.here_last);
        std::mem::swap(&mut room.past, &mut room.past_last);
        std::mem::swap(&mut room.run, &mut room.run_last);
        let bonus = &room.bonus[from..to];
        let (here, here_last) = (&mut room.here[..wide], &room.here_last[..wide]);
        let (past, past_last) = (&mut room.past[..wide], &room.past_last[..wide]);
        let (run, run_last) = (&mut room.run[..wide], &room.run_last[..wide]);
        // `NONE` is so low that a few points more or less leave it low.
        let mut gap = NONE;
        let mut beside = NONE;
        for at in 0..wide {
            // `past[at]`: the letter somewhere before this place, less what
            // the hole up to here costs.
            let (fresh, longer) = (beside - HOLE, gap - HOLE_LONGER);
            gap = fresh.max(longer).max(NONE);
            past[at] = gap;
            if keep && longer > fresh {
                room.held[row * wide + at] = true;
            }
            let mut points = NONE;
            let mut start = 0;
            if text[at].is(*letter, term.case) {
                if row == 0 {
                    start = bonus[at];
                    points = LETTER + start * FIRST;
                } else if at > 0 {
                    let run = run_last[at - 1];
                    let joined = here_last[at - 1] + LETTER + bonus[at].max(run).max(TOGETHER);
                    let apart = past_last[at - 1] + LETTER + bonus[at];
                    points = joined.max(apart);
                    start = if joined >= apart {
                        run.max(bonus[at])
                    } else {
                        bonus[at]
                    };
                    if points < NONE / 2 {
                        points = NONE;
                    } else if keep && joined >= apart {
                        room.joined[row * wide + at] = true;
                    }
                }
            }
            here[at] = points;
            run[at] = start;
            beside = points;
        }
    }
    let (end, best) = room.here[..wide]
        .iter()
        .enumerate()
        .filter(|(_, s)| **s > NONE / 2)
        .max_by_key(|(at, s)| (**s, std::cmp::Reverse(*at)))?;
    let best = *best;
    if let Some(marks) = marks {
        let mut at = end;
        for row in (0..term.text.len()).rev() {
            marks.push(from + at);
            if row == 0 {
                break;
            }
            if room.joined[row * wide + at] {
                at -= 1;
                continue;
            }
            // Back over the hole: `past_last[at - 1]` is where it was seen.
            at -= 1;
            while room.held[(row - 1) * wide + at] {
                at -= 1;
            }
            at -= 1;
        }
    }
    Some(best)
}

fn exact<T: Letter>(term: &Term, text: &[T], marks: Option<&mut Vec<usize>>) -> Option<i32> {
    let size = term.text.len();
    if size > text.len() {
        return None;
    }
    let here = |at: usize| {
        text[at..at + size]
            .iter()
            .zip(&term.text)
            .all(|(c, typed)| c.is(*typed, term.case))
    };
    let value = |at: usize| place(at.checked_sub(1).map(|b| text[b]), text[at]);
    let last = text.len() - size;
    let at = match term.how {
        How::Whole => (last == 0 && here(0)).then_some(0),
        How::Start => here(0).then_some(0),
        How::End => here(last).then_some(last),
        // The best placed, and the last of those: names are at the end.
        How::Exact | How::Loose => (0..=last)
            .filter(|at| here(*at))
            .max_by_key(|at| value(*at)),
    }?;
    if let Some(marks) = marks {
        marks.extend(at..at + size);
    }
    let value = value(at);
    let size = i32::try_from(size).unwrap_or(i32::MAX);
    Some(LETTER * size + value * FIRST + value.max(TOGETHER) * (size - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The texts that match, the best first.
    fn order<'a>(typed: &str, texts: &[&'a str]) -> Vec<&'a str> {
        let query = Query::parse(typed);
        let mut room = Room::default();
        let mut found: Vec<(i32, usize, usize)> = texts
            .iter()
            .enumerate()
            .filter_map(|(at, text)| {
                let points = score(&query, text, &mut room, None).filter(|p| *p != WEAK)?;
                Some((-points, text.len(), at))
            })
            .collect();
        found.sort_unstable();
        found.iter().map(|f| texts[f.2]).collect()
    }

    fn marked(typed: &str, text: &str) -> String {
        let mut marks = Vec::new();
        let found = score(
            &Query::parse(typed),
            text,
            &mut Room::default(),
            Some(&mut marks),
        );
        if found.is_none() {
            return "-".to_owned();
        }
        text.chars()
            .enumerate()
            .map(|(at, c)| if marks.contains(&at) { c } else { '.' })
            .collect()
    }

    #[test]
    fn the_best_goes_first() {
        for (typed, want) in [
            // The start of a word, before the middle of one.
            ("med", &["raft-medium.txt", "raft-comedy.txt"][..]),
            (
                "com",
                &["Web-Content/common.txt", "Web-Content/telecom.txt"],
            ),
            // Initials.
            ("rmd", &["raft-medium-directories.txt", "rima-de-dos.txt"]),
            // Together, before apart.
            ("rock", &["rockyou.txt", "r-o-c-k.txt"]),
            // In the name, before in the folders.
            ("dns", &["lists/dns.txt", "dns/lists.txt"]),
            // Shorter.
            ("common", &["common.txt", "common-old.txt"]),
            // Humps of a name.
            ("wc", &["WebContent", "newcomer"]),
        ] {
            let mut texts = want.to_vec();
            assert_eq!(order(typed, &texts), want, "{typed}");
            texts.reverse();
            assert_eq!(order(typed, &texts), want, "{typed}, from the end");
        }
    }

    #[test]
    fn each_word_has_to_match() {
        let texts = &[
            "Discovery/Web-Content/raft-medium-directories.txt",
            "Discovery/Web-Content/raft-medium-directories-lowercase.txt",
            "Discovery/Web-Content/raft-small-files.txt",
            "Discovery/DNS/subdomains-top1million-5000.txt",
        ];
        let names = |typed: &str| -> Vec<usize> {
            order(typed, texts)
                .iter()
                .filter_map(|t| texts.iter().position(|x| x == t))
                .collect()
        };
        assert_eq!(names("raft dir")[..2], [0, 1]);
        assert_eq!(names("dir raft")[..2], [0, 1]);
        assert_eq!(names("raft 'dir"), [0, 1]);
        assert_eq!(names("raft !lower"), [2, 0]);
        assert_eq!(names("raft !lower !small"), [0]);
        assert_eq!(names("'raft-s"), [2]);
        assert_eq!(names("^raft"), [0usize; 0]);
        assert_eq!(names("files.txt$"), [2]);
        assert_eq!(names("sub5000"), [3]);
        assert_eq!(names("DNS"), [3]);
        assert_eq!(names("dns")[0], 3);
        assert_eq!(names("Raft"), [0usize; 0]);
    }

    #[test]
    fn letters_scattered_all_over_are_not_a_match() {
        for (typed, text, want) in [
            ("udp", "ffuf  Nombres de parámetros por GET", false),
            ("smb", "impacket-GetUserSPNs olmeca.htb/svc_web", false),
            ("dcmt", "document.txt", true),
            ("rmd", "raft-medium-directories.txt", true),
            ("sub5000", "subdomains-top1million-5000.txt", true),
            ("rkyou", "rockyou.txt", true),
        ] {
            let found = score(&Query::parse(typed), text, &mut Room::default(), None);
            assert_eq!(
                found.is_some_and(|f| f != WEAK),
                want,
                "{typed} in {text}: {found:?}"
            );
        }
    }

    #[test]
    fn the_letters_that_matched_are_known() {
        for (typed, text, want) in [
            ("rmd", "raft-medium-dirs", "r....m......d..."),
            ("med", "raft-medium-dirs", ".....med........"),
            ("raft dirs", "raft-medium-dirs", "raft........dirs"),
            ("'ium", "raft-medium-dirs", "........ium....."),
            ("dirs !x", "raft-medium-dirs", "............dirs"),
            ("contrasena", "las contraseñas", "....contraseña."),
            ("ab", "a--b", "a..b"),
            ("aab", "a--ab", "a..ab"),
            ("abc", "a-b--c-abd", "a.b..c...."),
            ("zz", "raft", "-"),
        ] {
            assert_eq!(marked(typed, text), want, "{typed:?} in {text:?}");
        }
    }

    /// Every way of placing the letters, one by one: the slow and sure way.
    fn slow(term: &Term, text: &[u8], bonus: &[i32]) -> Option<i32> {
        fn go(
            term: &Term,
            text: &[u8],
            bonus: &[i32],
            row: usize,
            last: Option<(usize, i32)>,
        ) -> i32 {
            if row == term.text.len() {
                return 0;
            }
            let from = last.map_or(0, |l| l.0 + 1);
            let mut best = NONE;
            for at in from..text.len() {
                if !text[at].is(term.text[row], term.case) {
                    continue;
                }
                let mut options = Vec::new();
                match last {
                    None => options.push((LETTER + bonus[at] * FIRST, bonus[at])),
                    Some((l, run)) if l + 1 == at => {
                        options.push((
                            LETTER + bonus[at].max(run).max(TOGETHER),
                            run.max(bonus[at]),
                        ));
                    }
                    Some((l, _)) => {
                        let hole = (at - l - 2) as i32;
                        options.push((LETTER + bonus[at] - HOLE - hole * HOLE_LONGER, bonus[at]));
                    }
                }
                for (points, run) in options {
                    let rest = go(term, text, bonus, row + 1, Some((at, run)));
                    if rest > NONE {
                        best = best.max(points + rest);
                    }
                }
            }
            best
        }
        let best = go(term, text, bonus, 0, None);
        (best > NONE).then_some(best)
    }

    #[test]
    fn it_finds_nearly_the_best_way() {
        // Pseudo-random texts of few letters, so that there are many ways.
        let mut seed = 7u32;
        let mut next = |n: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (seed >> 16) % n
        };
        let mut room = Room::default();
        let mut same = 0;
        for _ in 0..3000 {
            let text: String = (0..next(12) + 1)
                .map(|_| ['a', 'b', '/', '-', 'A', 'c'][next(6) as usize])
                .collect();
            let typed: String = (0..next(3) + 1)
                .map(|_| ['a', 'b', 'c'][next(3) as usize])
                .collect();
            let query = Query::parse(&typed);
            let mut bonus = Vec::new();
            worth(text.as_bytes(), name_start(text.as_bytes()), &mut bonus);
            let sure = slow(&query.terms[0], text.as_bytes(), &bonus);
            let quick = score(&query, &text, &mut room, None);
            assert_eq!(sure.is_some(), quick.is_some(), "{typed:?} in {text:?}");
            if let (Some(sure), Some(quick)) = (sure, quick) {
                if quick == WEAK {
                    continue;
                }
                assert!(quick <= sure, "{typed:?} in {text:?}: {quick} > {sure}");
                same += u32::from(quick == sure);
                // All together at the start of a word is good enough.
                let small = text.to_lowercase();
                let whole = small
                    .match_indices(&typed)
                    .any(|(at, _)| bonus[at] >= AFTER_SIGN);
                assert!(
                    whole || sure - quick <= HUMP,
                    "{typed:?} in {text:?}: {quick} for {sure}"
                );
                let mut marks = Vec::new();
                score(&query, &text, &mut room, Some(&mut marks));
                marks.sort_unstable();
                let seen: String = marks
                    .iter()
                    .map(|at| text.as_bytes()[*at].to_ascii_lowercase() as char)
                    .collect();
                assert_eq!(seen, typed, "in {text:?} at {marks:?}");
            }
        }
        assert!(same > 1000, "{same}");
    }
}
