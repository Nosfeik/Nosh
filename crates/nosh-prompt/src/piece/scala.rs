//! Scala: the version its build asks for, which is the one it is compiled
//! with. The installed one is only that of whoever has it in its path.

use super::around::language::{self, Asked, COST, Language, version};
use super::{Does, Group, Icon, Kind, Tones};
use nosh_config::Token;

const SCALA: Language = Language {
    tools: &["scala"],
    vars: &[
        "SCALAENV_VERSION",
        "ASDF_SCALA_VERSION",
        "MISE_SCALA_VERSION",
    ],
    files: &[".scala-version"],
    project: &["build.sbt", "build.sc", ".scalafmt.conf"],
    ends: &["scala", "sc"],
    asks: |around| {
        // `scalaVersion := "3.3.4"`, also as `ThisBuild / scalaVersion`, or
        // `def scalaVersion = "3.3.4"` in Mill.
        let text = around.read(&around.nearest(&["build.sbt", "build.sc"])?)?;
        text.lines().find_map(|line| {
            let (_, after) = line.split("//").next()?.split_once("scalaVersion")?;
            let found = version(after.split('"').nth(1)?)?;
            Some(Asked::Exactly(found))
        })
    },
    program: "scala",
    ..Language::NEW
};

pub const KIND: Kind = Kind {
    title: ["Scala", "Scala"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(|around| language::find(around, &SCALA)),
    icon: Icon::new("\u{e737}").plain("scala", "scala").needed(),
    tones: Tones::new(Token::Var),
    word: ["con", "with"],
    vars: SCALA.vars,
    sample: "3.3.4",
    ..Kind::NEW
};

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn what_the_build_asks_for() {
        let dir = Folder::new("scala");
        dir.write(
            "app/build.sbt",
            "name := \"x\"\nThisBuild / scalaVersion := \"3.3.4\" // lts\n",
        );
        assert_eq!(dir.text(Piece::Scala, "app", &[]).as_deref(), Some("3.3.4"));
        dir.write("app/build.sbt", "scalaVersion := Versions.scala\n");
        assert_eq!(dir.text(Piece::Scala, "app", &[]), None);
    }
}
