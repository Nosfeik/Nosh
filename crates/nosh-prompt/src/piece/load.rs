//! How busy the processors are: the jobs that want one, over how many there
//! are. And the levels from which a number is worth saying, for all the
//! pieces that have one.

use super::{Around, Does, Group, Icon, Kind, Opt, Said, State, Takes, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Carga", "Load"],
    group: Group::System,
    does: Does::Find(find),
    icon: Icon::new("\u{f0e4}").called(["carga", "load"]).needed(),
    tones: Tones::new(Token::Dim),
    turn: 6,
    row: Some(6),
    options: &[
        Opt::new(
            "minutes",
            ["Minutos", "Minutes"],
            Takes::Names(&["1", "5", "15"]),
            "1",
        ),
        from("80"),
        critical("120"),
    ],
    sample: "3.42",
    sampled: State::Attention,
    ..Kind::NEW
};

/// Up to a thousand: a load is more than all the processors at times.
const PERCENT: Takes = Takes::Number(1000);

/// The level at which it is worth a look. Without `show = "always"`, a piece
/// says nothing before it.
pub(super) const fn from(usual: &'static str) -> Opt {
    Opt::new("from", ["Desde (%)", "From (%)"], PERCENT, usual)
}

/// The level at which it is wrong.
pub(super) const fn critical(usual: &'static str) -> Opt {
    Opt::new("critical", ["Grave (%)", "Critical (%)"], PERCENT, usual)
}

/// What a level is, with the options of [`from`] and [`critical`]; `None` when
/// it is not worth saying.
pub(super) fn level(around: &Around, percent: u32) -> Option<State> {
    if percent >= around.number("critical") {
        Some(State::Wrong)
    } else if percent >= around.number("from") {
        Some(State::Attention)
    } else {
        around.always().then_some(State::Normal)
    }
}

fn find(around: &Around) -> Option<Said> {
    let text = std::fs::read_to_string("/proc/loadavg").ok()?;
    say(around, &text, processors())
}

/// `0.52 0.61 0.70 2/1234 5678`: of the last minute, of five and of fifteen.
fn say(around: &Around, text: &str, processors: u32) -> Option<Said> {
    let at = match around.option("minutes") {
        "5" => 1,
        "15" => 2,
        _ => 0,
    };
    let load = text.split(' ').nth(at)?;
    let percent = load.parse::<f64>().ok()? / f64::from(processors.max(1)) * 100.0;
    // A number too big stays as the biggest.
    Some(Said::new(load).state(level(around, percent as u32)?))
}

fn processors() -> u32 {
    // SAFETY: it only answers a number.
    let count = unsafe { libc::sysconf(libc::_SC_NPROCESSORS_ONLN) };
    u32::try_from(count).unwrap_or(1)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::piece::{Here, kind};
    use nosh_config::section::{Own, Piece};
    use nosh_core::Shared;
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::Arc;

    /// What a piece has around with some settings, for the tests of what does
    /// not depend on this machine.
    pub fn around(piece: Piece, own: &[(&str, &str)]) -> Around {
        let mut said = Own::default();
        for (name, value) in own {
            said.set(name, Some(value));
        }
        let here = Here {
            cwd: PathBuf::from("/"),
            home: PathBuf::from("/home/x"),
            path: Vec::new(),
            ran: None,
            slow: 10,
            shared: Arc::new(Shared::new(None)),
            files: Arc::default(),
        };
        let vars = BTreeMap::new();
        Around::new(&Arc::new(here), kind(piece), &vars, Some(&said), true)
    }

    #[test]
    fn over_how_many_processors() {
        let look = |text: &str, own: &[(&str, &str)]| {
            say(&around(Piece::Load, own), text, 8).map(|s| (s.text, s.state))
        };
        let is = |text: &str, state| Some((text.to_owned(), state));
        let calm = "0.52 6.80 11.00 2/1234 5678\n";
        assert_eq!(look(calm, &[]), None);
        assert_eq!(look(calm, &[("show", "always")]), is("0.52", State::Normal));
        assert_eq!(
            look(calm, &[("minutes", "5")]),
            is("6.80", State::Attention)
        );
        assert_eq!(look(calm, &[("minutes", "15")]), is("11.00", State::Wrong));
        assert_eq!(look(calm, &[("from", "5")]), is("0.52", State::Attention));
        assert_eq!(look("", &[]), None);
        let sample = say(&around(Piece::Load, &[]), KIND.sample, 4);
        assert_eq!(sample, Some(Said::new(KIND.sample).state(KIND.sampled)));
        assert!(processors() > 0);
    }
}
