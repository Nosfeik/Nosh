//! The engagement in force, and for how long it has been, or what is left of
//! it when it has an end: `nosh eng set UNTIL=2027-01-15`.

use super::{Around, Cost, Does, Group, Icon, Kind, Opt, Said, State, Takes, Tones};
use nosh_config::Token;
use nosh_engage::Current;
use nosh_engage::time::Stamp;

pub const KIND: Kind = Kind {
    title: ["Engagement", "Engagement"],
    group: Group::Work,
    cost: Cost::File,
    does: Does::Find(find),
    icon: Icon::new("\u{f0b1}").plain("◆", ""),
    tones: Tones::new(Token::Dim).fill(Token::Var),
    turn: 17,
    row: Some(17),
    stays: 60,
    word: ["en", "on"],
    options: &[Opt::new("days", ["Días", "Days"], Takes::Flag, "true")],
    sample: "olmeca 3d",
    ..Kind::NEW
};

/// The variable of the engagement with the day it ends.
const UNTIL: &str = "UNTIL";
const DAY: i64 = 86_400_000;

fn find(around: &Around) -> Option<Said> {
    let current = nosh_engage::current();
    let created = || {
        let file = around.read(&current.folder.join("engagement.toml"))?;
        created(&file)
    };
    say(&current, around.on("days"), created, Stamp::now())
}

fn say(
    current: &Current,
    days: bool,
    created: impl FnOnce() -> Option<Stamp>,
    now: Stamp,
) -> Option<Said> {
    let name = current.engagement.as_str();
    if name.is_empty() {
        return None;
    }
    let short = crate::text::middle(name, 24);
    if !days {
        return Some(Said::new(short));
    }
    let until = current.vars.get(UNTIL).and_then(|text| end(text));
    let (text, state) = match (until, created()) {
        (Some(until), _) => {
            let left = until.0 - now.0;
            let state = match left {
                ..0 => State::Wrong,
                0..DAY => State::Attention,
                _ => State::Normal,
            };
            // As in a launch: `T-2d` before the end and `T+1d` after it.
            let sign = if left < 0 { '+' } else { '-' };
            (format!("{short} T{sign}{}", long(left.abs())), state)
        }
        (None, Some(created)) => {
            let open = (now.0 - created.0).max(0);
            (format!("{short} {}", long(open)), State::Normal)
        }
        (None, None) => (short.clone(), State::Normal),
    };
    Some(Said::new(text).short(short).state(state))
}

/// A day without an hour is all of it.
fn end(text: &str) -> Option<Stamp> {
    let start = Stamp::parse(text)?;
    let whole = text.trim().len() <= 10;
    Some(Stamp(start.0 + if whole { DAY } else { 0 }))
}

/// Days, or hours in the last one.
fn long(millis: i64) -> String {
    match millis {
        DAY.. => format!("{}d", millis / DAY),
        _ => format!("{}h", millis / 3_600_000),
    }
}

/// The date `engagement.toml` says it was created.
fn created(file: &str) -> Option<Stamp> {
    let line = file.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key.trim() == "created").then_some(value)
    })?;
    Stamp::parse(line.trim().trim_matches('"'))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> Stamp {
        Stamp::parse("2026-12-27T12:00:00Z").unwrap()
    }

    fn said(until: Option<&str>, days: bool) -> Option<Said> {
        let mut current = Current::default();
        current.engagement = "olmeca".to_owned();
        if let Some(until) = until {
            current.vars.insert(UNTIL.to_owned(), until.to_owned());
        }
        let file = "# mine\ncreated = \"2026-12-24T09:00:00.000Z\"\ntargets = []\n";
        say(&current, days, || created(file), now())
    }

    #[test]
    fn how_long_it_has_been() {
        assert_eq!(
            said(None, true),
            Some(Said::new("olmeca 3d").short("olmeca"))
        );
        assert_eq!(said(None, false), Some(Said::new("olmeca")));
        assert_eq!(say(&Current::default(), true, || None, now()), None);
    }

    #[test]
    fn what_is_left() {
        for (until, text, state) in [
            ("2027-01-15T12:00:00Z", "olmeca T-19d", State::Normal),
            ("2026-12-27T17:30:00Z", "olmeca T-5h", State::Attention),
            ("2026-12-25T10:00:00Z", "olmeca T+2d", State::Wrong),
        ] {
            let want = Said::new(text).short("olmeca").state(state);
            assert_eq!(said(Some(until), true), Some(want), "{until}");
        }
        // Not a date: as if nobody had said it.
        let text = said(Some("soon"), true).unwrap().text;
        assert_eq!(text, "olmeca 3d");
    }

    #[test]
    fn a_day_ends_with_it() {
        let day = end("2026-12-27").unwrap();
        assert_eq!(day.0 - Stamp::parse("2026-12-27").unwrap().0, DAY);
        let hour = end("2026-12-27 18:00").unwrap();
        assert_eq!(hour, Stamp::parse("2026-12-27 18:00").unwrap());
    }
}
