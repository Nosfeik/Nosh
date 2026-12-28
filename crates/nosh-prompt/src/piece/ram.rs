//! How much of the memory is taken. What the system keeps only in case it is
//! needed (the disk's cache) counts as free.

use super::load::{critical, from, level};
use super::{Around, Does, Group, Icon, Kind, Opt, Said, State, Takes, Tones};
use nosh_config::Token;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

pub const KIND: Kind = Kind {
    title: ["Memoria", "Memory"],
    group: Group::System,
    does: Does::Find(find),
    icon: Icon::new("\u{f035b}")
        .before("\u{f85a}")
        .plain("ram", "ram")
        .needed(),
    tones: Tones::new(Token::Dim),
    turn: 6,
    row: Some(6),
    options: &[SAYS, from("85"), critical("95")],
    sample: "88%",
    sampled: State::Attention,
    ..Kind::NEW
};

/// What is said of something with a size.
pub(super) const SAYS: Opt = Opt::new(
    "says",
    ["Dice", "Says"],
    Takes::Names(&["percent", "used", "free"]),
    "percent",
);

/// Of the memory or of the swap, in KiB.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Taken {
    pub total: u64,
    pub free: u64,
}

/// The prompt that is sent again because git has finished says the same
/// number, and two pieces read the file once.
const TRUST: Duration = Duration::from_secs(2);

/// The memory and the swap.
pub(super) fn memory() -> Option<[Taken; 2]> {
    static KNOWN: Mutex<Option<(Instant, [Taken; 2])>> = Mutex::new(None);
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((when, both)) = *known
        && when.elapsed() < TRUST
    {
        return Some(both);
    }
    let both = parse(&std::fs::read_to_string("/proc/meminfo").ok()?);
    *known = Some((Instant::now(), both));
    Some(both)
}

fn parse(text: &str) -> [Taken; 2] {
    let [mut ram, mut swap] = [Taken::default(); 2];
    for line in text.lines() {
        let Some((name, value)) = line.split_once(':') else {
            continue;
        };
        let into = match name {
            "MemTotal" => &mut ram.total,
            "MemAvailable" => &mut ram.free,
            "SwapTotal" => &mut swap.total,
            "SwapFree" => &mut swap.free,
            _ => continue,
        };
        let number = value.split_whitespace().next();
        *into = number.and_then(|n| n.parse().ok()).unwrap_or(0);
    }
    [ram, swap]
}

/// What a piece says of it, or nothing if there is none or it is not worth it.
pub(super) fn say(around: &Around, taken: Taken) -> Option<Said> {
    let used = taken.total.saturating_sub(taken.free);
    let percent = (used * 100).checked_div(taken.total)?;
    let state = level(around, u32::try_from(percent).unwrap_or(100))?;
    let text = match around.option("says") {
        "used" => size(used),
        "free" => size(taken.free),
        _ => format!("{percent}%"),
    };
    Some(Said::new(text).state(state))
}

/// `812M`, `7.3G`, `1.8T`, out of KiB.
pub(super) fn size(kib: u64) -> String {
    let mut size = kib as f64;
    let mut units = "KMGTPE".chars();
    let mut unit = units.next().unwrap_or('K');
    while size >= 1000.0 {
        let Some(next) = units.next() else { break };
        (size, unit) = (size / 1024.0, next);
    }
    if size < 9.95 && unit != 'K' {
        format!("{size:.1}{unit}")
    } else {
        format!("{size:.0}{unit}")
    }
}

fn find(around: &Around) -> Option<Said> {
    say(around, memory()?[0])
}

#[cfg(test)]
mod tests {
    use super::super::State;
    use super::super::load::tests::around;
    use super::*;
    use nosh_config::section::Piece;

    #[test]
    fn what_the_kernel_says() {
        let text = "MemTotal:       31457280 kB\nMemFree:         1048576 kB\n\
            MemAvailable:   15728640 kB\nSwapTotal:             0 kB\nSwapFree: 0 kB\n";
        let [ram, swap] = parse(text);
        assert_eq!((ram.total, ram.free), (31_457_280, 15_728_640));
        assert_eq!(swap, Taken::default());
        let says = |own: &[(&str, &str)], free: u64| {
            let taken = Taken { free, ..ram };
            say(&around(Piece::Ram, own), taken).map(|s| (s.text, s.state))
        };
        let is = |text: &str, state| Some((text.to_owned(), state));
        assert_eq!(says(&[], 15_728_640), None);
        let always = ("show", "always");
        assert_eq!(says(&[always], 15_728_640), is("50%", State::Normal));
        let free = [always, ("says", "free")];
        assert_eq!(says(&free, 15_728_640), is("15G", State::Normal));
        assert_eq!(says(&[], 3_145_728), is("90%", State::Attention));
        // The sample, which is not said with less.
        assert_eq!(says(&[], 3_700_000), is(KIND.sample, KIND.sampled));
        assert_eq!(
            says(&[("says", "used")], 1_000_000),
            is("29G", State::Wrong)
        );
        assert_eq!(say(&around(Piece::Ram, &[always]), swap), None);
        assert!(memory().is_some_and(|both| both[0].total > 0));
    }

    #[test]
    fn sizes() {
        for (kib, text) in [
            (0, "0K"),
            (999, "999K"),
            (1023, "1.0M"),
            (831_488, "812M"),
            (7_654_604, "7.3G"),
            (15_728_640, "15G"),
            (1_932_735_283, "1.8T"),
        ] {
            assert_eq!(size(kib), text);
        }
    }
}
