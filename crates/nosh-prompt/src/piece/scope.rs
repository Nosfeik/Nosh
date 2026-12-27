//! That the target cannot be touched, and which one it is when there are
//! several.

use super::{Around, Does, Group, Icon, Kind, Said, State, Tones};
use nosh_config::Token;
use nosh_engage::target::Rules;
use nosh_engage::{Current, Scope};

pub const KIND: Kind = Kind {
    title: ["Alcance", "Scope"],
    group: Group::Work,
    does: Does::Find(find),
    icon: Icon::new("\u{f278}").plain("▢", ""),
    tones: Tones::new(Token::Dim).fill(Token::Path),
    turn: 25,
    row: Some(25),
    stays: 90,
    vars: &["NOSH_LANG"],
    sample: "2/3",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let english = around.var("NOSH_LANG").is_some_and(|l| l.starts_with("en"));
    say(&nosh_engage::current(), english, around.always())
}

/// `always`: also with a single target.
fn say(current: &Current, english: bool, always: bool) -> Option<Said> {
    let target = current.target.as_ref();
    // Against what was agreed alone: a target is known from the moment it is
    // set, wherever it is.
    let agreed = Rules::new(&current.scope);
    if target.is_some_and(|t| agreed.check(&t.place) == Scope::Out) {
        let text = ["fuera de alcance", "out of scope"][usize::from(english)];
        let short = ["fuera", "out"][usize::from(english)];
        return Some(Said::new(text).short(short).state(State::Wrong));
    }
    let all = current.targets.len();
    if all < if always { 1 } else { 2 } {
        return None;
    }
    let place = |t: &nosh_engage::Target| {
        let mine = |text: &String| *text == t.text || *text == t.host;
        current.targets.iter().position(mine)
    };
    Some(Said::new(match target.and_then(place) {
        Some(at) => format!("{}/{all}", at + 1),
        None => all.to_string(),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nosh_config::section::Engage;

    /// What an engagement on disk says.
    fn current(name: &str, target: &str, targets: &[&str], scope: &[&str]) -> Current {
        let root = std::env::temp_dir().join(format!("nosh-scope-{name}-{}", std::process::id()));
        std::fs::create_dir_all(root.join("olmeca")).unwrap();
        std::fs::write(root.join(".current"), "olmeca\n").unwrap();
        let text = format!("target = {target:?}\ntargets = {targets:?}\nscope = {scope:?}\n");
        std::fs::write(root.join("olmeca/engagement.toml"), text).unwrap();
        let current = Current::read(&Engage {
            engagements: Some(root.to_string_lossy().into_owned()),
            ..Engage::default()
        });
        std::fs::remove_dir_all(&root).unwrap();
        current
    }

    #[test]
    fn out_of_the_scope() {
        let out = current(
            "out",
            "10.10.12.9",
            &["10.10.11.42", "10.10.12.9"],
            &["10.10.11.0/24"],
        );
        let want = Said::new("fuera de alcance")
            .short("fuera")
            .state(State::Wrong);
        assert_eq!(say(&out, false, false), Some(want));
        assert_eq!(say(&out, true, false).unwrap().text, "out of scope");
        let never = current(
            "never",
            "10.10.11.1",
            &[],
            &["10.10.11.0/24", "!10.10.11.1"],
        );
        assert_eq!(say(&never, false, false).unwrap().state, State::Wrong);
    }

    #[test]
    fn which_one_of_them() {
        let all = &["10.10.11.10", "10.10.11.42", "10.10.11.50"];
        let two = current("two", "10.10.11.42", all, &[]);
        assert_eq!(say(&two, false, false), Some(Said::new("2/3")));
        let one = current("one", "10.10.11.42", &["10.10.11.42"], &[]);
        assert_eq!(say(&one, false, false), None);
        assert_eq!(say(&one, false, true), Some(Said::new("1/1")));
        assert_eq!(say(&Current::default(), false, true), None);
    }
}
