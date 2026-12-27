//! Go: the least version that `go.mod` or `go.work` asks for, and the
//! installed one, which says it in the `VERSION` of its folder.

use super::around::language::{self, Asked, COST, Language, version};
use super::{Around, Does, Group, Icon, Kind, Tones};
use nosh_config::Token;

const GO: Language = Language {
    tools: &["golang", "go"],
    vars: &["GOENV_VERSION", "ASDF_GOLANG_VERSION", "MISE_GO_VERSION"],
    files: &[".go-version"],
    project: &["go.mod", "go.work"],
    asks,
    program: "go",
    own: |around, file| {
        let text = around.read(&file.ancestors().nth(2)?.join("VERSION"))?;
        Some(text.strip_prefix("go")?.to_owned())
    },
    ..Language::NEW
};

/// `go 1.23` is the least; `toolchain go1.23.4`, the one it takes.
fn asks(around: &Around) -> Option<Asked> {
    let text = around.read(&around.nearest(GO.project)?)?;
    let after = |name: &str| {
        text.lines().find_map(|line| {
            let mut words = line.split_whitespace();
            (words.next()? == name).then(|| words.next())?
        })
    };
    let toolchain = after("toolchain").and_then(|t| t.strip_prefix("go"));
    version(toolchain.or_else(|| after("go"))?).map(Asked::AtLeast)
}

pub const KIND: Kind = Kind {
    title: ["Go", "Go"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(|around| language::find(around, &GO)),
    icon: Icon::new("\u{e627}").plain("go", "go").needed(),
    tones: Tones::new(Token::Var),
    word: ["con", "with"],
    vars: GO.vars,
    sample: "1.23.4",
    ..Kind::NEW
};

#[cfg(test)]
mod tests {
    use super::super::State;
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn the_installed_one_and_the_least() {
        let dir = Folder::new("go");
        dir.write("app/go.mod", "module olmeca\n\ngo 1.21 // least\n");
        dir.program("lib/go/bin/go");
        dir.write("lib/go/VERSION", "go1.23.4\ntime 2024-11-27T20:21:32Z\n");
        dir.link("bin/go", "../lib/go/bin/go");
        let says = |vars: &[&str]| dir.says(Piece::Go, "app", vars, &[]).unwrap();
        assert_eq!(says(&[]).text, "1.21");
        let said = says(&["PATH=@/bin"]);
        assert_eq!((said.text.as_str(), said.state), ("1.23.4", State::Normal));
        dir.write(
            "app/go.mod",
            "module olmeca\ngo 1.23.0\ntoolchain go1.24.1\n",
        );
        assert_eq!(says(&["PATH=@/bin"]).state, State::Attention);
        assert_eq!(dir.text(Piece::Go, ".", &["PATH=@/bin"]), None);
    }
}
