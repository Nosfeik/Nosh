//! Java: the `release` that every JDK has in its folder says its version.

use super::around::formats::value;
use super::around::language::{self, COST, Language};
use super::{Does, Group, Icon, Kind, Tones};
use nosh_config::Token;
use std::path::PathBuf;

const JAVA: Language = Language {
    tools: &["java"],
    vars: &["JENV_VERSION", "ASDF_JAVA_VERSION", "MISE_JAVA_VERSION"],
    files: &[".java-version"],
    project: &[
        "pom.xml",
        "build.gradle",
        "build.gradle.kts",
        "settings.gradle",
        "settings.gradle.kts",
        "AndroidManifest.xml",
    ],
    ends: &["java", "jar"],
    asks: |around| {
        // `java=21.0.5-tem`, of SDKMAN.
        let text = around.read(&around.nearest(&[".sdkmanrc"])?)?;
        let found = value(&text, "", "java")?;
        language::version(&found).map(language::Asked::Exactly)
    },
    program: "java",
    own: |around, file| {
        // `$JAVA_HOME` goes first for what is built, and `java` for the rest.
        let home = around.var("JAVA_HOME").map(PathBuf::from);
        let folder = home.or_else(|| Some(file.ancestors().nth(2)?.to_owned()))?;
        let release = |folder: PathBuf| around.read(&folder.join("release"));
        let text = release(folder.clone()).or_else(|| release(folder.parent()?.to_owned()))?;
        value(&text, "", "JAVA_VERSION")
    },
};

pub const KIND: Kind = Kind {
    title: ["Java", "Java"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(|around| language::find(around, &JAVA)),
    icon: Icon::new("\u{e738}").plain("java", "java").needed(),
    tones: Tones::new(Token::Var),
    word: ["con", "with"],
    vars: &[
        "JENV_VERSION",
        "ASDF_JAVA_VERSION",
        "MISE_JAVA_VERSION",
        "JAVA_HOME",
    ],
    sample: "21.0.5",
    ..Kind::NEW
};

#[cfg(test)]
mod tests {
    use super::super::State;
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn what_the_jdk_says_of_itself() {
        let dir = Folder::new("java");
        dir.write("app/pom.xml", "");
        dir.program("jvm/java-21/bin/java");
        dir.write(
            "jvm/java-21/release",
            "IMPLEMENTOR=\"x\"\nJAVA_VERSION=\"21.0.5\"\n",
        );
        dir.write("jvm/java-17/release", "JAVA_VERSION=\"17.0.13\"\n");
        dir.link("bin/java", "../jvm/java-21/bin/java");
        let says = |vars: &[&str]| dir.says(Piece::Java, "app", vars, &[]).unwrap();
        assert_eq!(says(&["PATH=@/bin"]).text, "21.0.5");
        let other = says(&["PATH=@/bin", "JAVA_HOME=@/jvm/java-17"]);
        assert_eq!(other.text, "17.0.13");
        dir.write("app/.java-version", "temurin-17.0\n");
        assert_eq!(says(&["PATH=@/bin"]).state, State::Attention);
        assert_eq!(says(&[]).text, "17.0");
    }
}
