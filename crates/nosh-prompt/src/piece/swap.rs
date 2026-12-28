//! How much of the swap is taken; nothing on a machine without any.

use super::load::{critical, from};
use super::ram::{SAYS, memory, say};
use super::{Around, Does, Group, Icon, Kind, Said, State, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Swap", "Swap"],
    group: Group::System,
    does: Does::Find(find),
    icon: Icon::new("\u{f0ec}").plain("swap", "swap").needed(),
    tones: Tones::new(Token::Dim),
    turn: 6,
    row: Some(6),
    options: &[SAYS, from("60"), critical("90")],
    sample: "64%",
    sampled: State::Attention,
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    say(around, memory()?[1])
}

#[cfg(test)]
mod tests {
    use super::super::State;
    use super::super::load::tests::around;
    use super::super::ram::Taken;
    use super::*;
    use nosh_config::section::Piece;

    #[test]
    fn with_levels_of_its_own() {
        let says = |free| {
            let taken = Taken { total: 1000, free };
            say(&around(Piece::Swap, &[]), taken).map(|s| s.state)
        };
        let taken = Taken {
            total: 100,
            free: 36,
        };
        let sample = say(&around(Piece::Swap, &[]), taken);
        assert_eq!(sample, Some(Said::new(KIND.sample).state(KIND.sampled)));
        assert_eq!(says(500), None);
        assert_eq!(says(300), Some(State::Attention));
        assert_eq!(says(50), Some(State::Wrong));
    }
}
