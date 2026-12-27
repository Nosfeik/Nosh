//! The environment of Elastic Beanstalk that `eb` uses here: the one of the
//! branch, or the usual one of the folder.

use super::around::cloud::{COST, named};
use super::around::formats::yaml;
use super::{Around, Does, Group, Icon, Kind, Said, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Elastic Beanstalk", "Elastic Beanstalk"],
    group: Group::Cloud,
    cost: COST,
    does: Does::Find(find),
    icon: Icon::new("\u{f06c}").plain("eb", "eb").needed(),
    tones: Tones::new(Token::Command),
    turn: 42,
    word: ["en", "in"],
    with: &["eb"],
    sample: "olmeca-env",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let file = around.nearest(&[".elasticbeanstalk/config.yml"])?;
    let work = file.parent()?.parent()?.to_owned();
    let config = yaml(&around.read(&file)?);
    let place = crate::git::Place {
        git: work.join(".git"),
        work,
    };
    let branch = match crate::git::head(&place) {
        Some(crate::facts::Head::Branch(name)) => name,
        _ => "default".to_owned(),
    };
    let of = |branch: &str| {
        config
            .text(&["branch-defaults", branch, "environment"])
            .or_else(|| config.text(&["environment-defaults", branch, "environment"]))
    };
    let name = of(&branch).or_else(|| of("default"));
    let name = name.or_else(|| config.text(&["global", "environment"]))?;
    named(name, name)
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn the_one_of_the_branch() {
        let dir = Folder::new("beanstalk");
        dir.write(
            "app/.elasticbeanstalk/config.yml",
            "branch-defaults:\n  default:\n    environment: web-env\n  release:\n    environment: web-prod\nglobal:\n  application_name: web\n",
        );
        dir.write("app/src/x", "");
        let text = || dir.text(Piece::Beanstalk, "app/src", &[]);
        assert_eq!(text().as_deref(), Some("web-env"));
        dir.write("app/.git/HEAD", "ref: refs/heads/release\n");
        assert_eq!(text().as_deref(), Some("web-prod"));
    }
}
