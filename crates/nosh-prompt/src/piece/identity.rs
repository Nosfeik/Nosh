//! Who one is for the target: the user and the domain of the engagement, `nosh
//! eng set LOGIN=svc_web DOMAIN=olmeca.htb`, or the `USER` and `DOMAIN` that
//! were given by hand to this shell, as Exegol does.

use super::{Around, Does, Group, Icon, Kind, Said, State, Tones};
use nosh_config::Token;
use nosh_engage::Current;

pub const KIND: Kind = Kind {
    title: ["Identidad", "Identity"],
    group: Group::Work,
    does: Does::Find(find),
    icon: Icon::new("\u{f007}").plain("☺", ""),
    tones: Tones::new(Token::Accent),
    turn: 35,
    row: Some(35),
    word: ["como", "as"],
    vars: &["DOMAIN", "USER", "USERNAME"],
    sample: "svc_web@olmeca.htb",
    sampled: State::Theirs,
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let domain = around.var("DOMAIN");
    // zsh always knows in `USERNAME` who one is in this machine.
    let given = around.var("USER").filter(|user| {
        let mine = around.var("USERNAME");
        domain.is_some() && mine.is_some_and(|mine| mine != *user)
    });
    say(&nosh_engage::current(), given, domain)
}

/// `user` and `domain`: the ones of this shell. The user is what is known
/// when the engagement does not say it.
fn say(current: &Current, user: Option<&str>, domain: Option<&str>) -> Option<Said> {
    let of = |name: &str| {
        let value = current.vars.get(name).map(String::as_str);
        value.filter(|value| !value.is_empty())
    };
    let user = of("LOGIN").or(user);
    let domain = domain.or_else(|| of("DOMAIN"));
    let text = match (user, domain) {
        // `olmeca\svc_web` and `svc_web@olmeca.htb` have it already.
        (Some(user), Some(domain)) if !user.contains(['\\', '@']) => format!("{user}@{domain}"),
        (Some(one), _) | (None, Some(one)) => one.to_owned(),
        (None, None) => return None,
    };
    let said = Said::new(crate::text::middle(&text, 40)).state(State::Theirs);
    Some(match user {
        Some(user) => said.short(crate::text::middle(user, 20)),
        None => said,
    })
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::says;
    use super::*;
    use nosh_config::section::Piece;
    use std::path::Path;

    fn said(vars: &[(&str, &str)], domain: Option<&str>) -> Option<(String, Option<String>)> {
        let own = |(name, value): &(&str, &str)| ((*name).to_owned(), (*value).to_owned());
        let mut current = Current::default();
        current.vars = vars.iter().map(own).collect();
        say(&current, None, domain).map(|s| (s.text, s.short))
    }

    #[test]
    fn who_and_where() {
        let user = ("LOGIN", "svc_web");
        let domain = ("DOMAIN", "olmeca.htb");
        let short = Some("svc_web".to_owned());
        assert_eq!(
            said(&[user, domain], None),
            Some(("svc_web@olmeca.htb".to_owned(), short))
        );
        assert_eq!(said(&[user], None).unwrap().0, "svc_web");
        assert_eq!(said(&[domain], None), Some(("olmeca.htb".to_owned(), None)));
        assert_eq!(
            said(&[user, domain], Some("mixteca.htb")).unwrap().0,
            "svc_web@mixteca.htb"
        );
        let whole = ("LOGIN", "OLMECA\\administrator");
        assert_eq!(
            said(&[whole, domain], None).unwrap().0,
            "OLMECA\\administrator"
        );
        assert_eq!(said(&[], None), None);
        assert_eq!(said(&[("LOGIN", "")], None), None);
    }

    #[test]
    fn the_ones_given_to_the_shell() {
        let ask = |vars: &[&str]| says(Piece::Identity, Path::new("/"), vars, &[]).map(|s| s.text);
        let all = ["USER=svc_web", "USERNAME=root", "DOMAIN=olmeca.htb"];
        assert_eq!(ask(&all).as_deref(), Some("svc_web@olmeca.htb"));
        // Who one is in this machine is not news.
        assert_eq!(ask(&["USER=me", "USERNAME=me"]), None);
        assert_eq!(ask(&["USER=me", "USERNAME=root"]), None);
        let domain = ask(&["USER=me", "USERNAME=me", "DOMAIN=olmeca.htb"]);
        assert_eq!(domain.as_deref(), Some("olmeca.htb"));
    }
}
