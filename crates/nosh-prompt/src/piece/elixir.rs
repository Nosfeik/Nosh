//! Elixir: its folder has a `VERSION`, or says it in the file that describes
//! it to Erlang.

use super::around::language::{self, Asked, COST, Language, version};
use super::{Does, Group, Icon, Kind, Tones};
use nosh_config::Token;

const ELIXIR: Language = Language {
    tools: &["elixir"],
    vars: &[
        "EXENV_VERSION",
        "ASDF_ELIXIR_VERSION",
        "MISE_ELIXIR_VERSION",
    ],
    files: &[".exenv-version"],
    project: &["mix.exs"],
    ends: &["ex", "exs"],
    asks: |around| {
        // `elixir: "~> 1.17",`
        let text = around.read(&around.nearest(&["mix.exs"])?)?;
        let after = text
            .lines()
            .find_map(|line| line.trim().strip_prefix("elixir:"))?;
        let bare = after
            .split('"')
            .nth(1)?
            .trim_start_matches(['~', '>', '=', ' ']);
        version(bare).map(Asked::AtLeast)
    },
    program: "elixir",
    own: |around, file| {
        let root = file.ancestors().nth(2)?;
        if let Some(text) = around.read(&root.join("VERSION")) {
            return Some(text.to_string());
        }
        let folders = ["lib/elixir/ebin", "lib/elixir/lib/elixir/ebin"];
        let mut files = folders.iter().map(|f| root.join(f).join("elixir.app"));
        let text = files.find_map(|file| around.read(&file))?;
        Some(text.split("{vsn,").nth(1)?.split('"').nth(1)?.to_owned())
    },
};

pub const KIND: Kind = Kind {
    title: ["Elixir", "Elixir"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(|around| language::find(around, &ELIXIR)),
    icon: Icon::new("\u{e62d}").plain("ex", "ex").needed(),
    tones: Tones::new(Token::Var),
    word: ["con", "with"],
    vars: ELIXIR.vars,
    sample: "1.17.3",
    ..Kind::NEW
};

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn what_mix_asks_for_and_the_installed_one() {
        let dir = Folder::new("elixir");
        dir.write(
            "app/mix.exs",
            "  def project do\n    [\n      elixir: \"~> 1.17\",\n",
        );
        let text = |vars: &[&str]| dir.text(Piece::Elixir, "app", vars);
        assert_eq!(text(&[]).as_deref(), Some("1.17"));
        dir.program("lib/elixir/bin/elixir");
        dir.write(
            "lib/elixir/lib/elixir/ebin/elixir.app",
            "{application,elixir,[{description,\"elixir\"},{vsn,\"1.17.3\"}]}.",
        );
        let path = ["PATH=@/lib/elixir/bin"];
        assert_eq!(text(&path).as_deref(), Some("1.17.3"));
        dir.write("lib/elixir/VERSION", "1.18.1\n");
        assert_eq!(text(&path).as_deref(), Some("1.18.1"));
    }
}
