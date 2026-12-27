//! Ruby, of rbenv, rvm, asdf or the system.

use super::around::language::{self, Asked, COST, Language, version};
use super::{Does, Group, Icon, Kind, Tones};
use nosh_config::Token;

const RUBY: Language = Language {
    tools: &["ruby"],
    vars: &["RBENV_VERSION", "ASDF_RUBY_VERSION", "MISE_RUBY_VERSION"],
    files: &[".ruby-version"],
    project: &["Gemfile", "Rakefile", ".ruby-gemset"],
    ends: &["gemspec"],
    asks: |around| {
        // `ruby "3.3.0"` or `ruby '~> 3.3'` in the `Gemfile`.
        let text = around.read(&around.nearest(&["Gemfile"])?)?;
        text.lines().find_map(|line| {
            let asked = line.trim().strip_prefix("ruby ")?.trim();
            let bare = asked.trim_start_matches(['"', '\'', '~', '>', '=', '^', ' ']);
            let found = version(bare).filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))?;
            Some(if asked.contains('>') {
                Asked::AtLeast(found)
            } else {
                Asked::Exactly(found)
            })
        })
    },
    program: "ruby",
    ..Language::NEW
};

pub const KIND: Kind = Kind {
    title: ["Ruby", "Ruby"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(|around| language::find(around, &RUBY)),
    icon: Icon::new("\u{e739}").plain("rb", "rb").needed(),
    tones: Tones::new(Token::Var),
    word: ["con", "with"],
    vars: RUBY.vars,
    sample: "3.3.0",
    ..Kind::NEW
};

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn what_the_project_asks_for_and_rbenv_has() {
        let dir = Folder::new("ruby");
        dir.write("app/Gemfile", "source 'x'\nruby '~> 3.2'\n");
        assert_eq!(dir.text(Piece::Ruby, "app", &[]).as_deref(), Some("3.2"));
        dir.program(".rbenv/versions/3.3.0/bin/ruby");
        let path = ["PATH=@/.rbenv/versions/3.3.0/bin"];
        assert_eq!(
            dir.text(Piece::Ruby, "app", &path).as_deref(),
            Some("3.3.0")
        );
        dir.write("app/.ruby-version", "ruby-3.1.4\n");
        assert_eq!(dir.text(Piece::Ruby, "app", &[]).as_deref(), Some("3.1.4"));
    }
}
