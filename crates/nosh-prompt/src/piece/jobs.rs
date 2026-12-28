//! The jobs behind: how many, and whether one is stopped, which is how a scan
//! that somebody left with Ctrl+Z does nothing for an hour.

use super::{Around, Does, Group, Icon, Kind, Said, State, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Trabajos atrás", "Background jobs"],
    group: Group::Shell,
    does: Does::Find(find),
    icon: Icon::new("\u{f013}")
        .plain("⚙", "")
        .called(["trabajos", "jobs"])
        .needed(),
    tones: Tones::new(Token::Accent),
    turn: 40,
    row: Some(40),
    word: ["con", "with"],
    vars: &["jobstates"],
    sample: "2",
    ..Kind::NEW
};

/// `running:+:4242=running suspended:-:4250=suspended`: a word for each job,
/// or more if it has several programs.
fn find(around: &Around) -> Option<Said> {
    let states = around.var("jobstates").unwrap_or_default();
    let jobs = || states.split(' ').filter(|w| w.matches(':').count() >= 2);
    let count = jobs().count();
    if count == 0 && !around.always() {
        return None;
    }
    let stopped = jobs().any(|job| job.starts_with("suspended"));
    Some(Said::new(count.to_string()).state(if stopped {
        State::Attention
    } else {
        State::Normal
    }))
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::says;
    use super::*;
    use nosh_config::section::Piece;
    use std::path::Path;

    #[test]
    fn how_many_and_whether_one_is_stopped() {
        let look = |states: &str, own: &[&str]| {
            let var = format!("jobstates={states}");
            let said = says(Piece::Jobs, Path::new("/"), &[&var], own)?;
            Some((said.text, said.state))
        };
        let is = |text: &str, state| Some((text.to_owned(), state));
        assert_eq!(look("", &[]), None);
        assert_eq!(look("", &["show=always"]), is("0", State::Normal));
        let one = "running:+:4242=running";
        assert_eq!(look(one, &[]), is("1", State::Normal));
        // A pipeline is one job.
        let two = "running:-:10=running:11=running suspended:+:12=suspended (tty input)";
        assert_eq!(look(two, &[]), is("2", State::Attention));
    }
}
