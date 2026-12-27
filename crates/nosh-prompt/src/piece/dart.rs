//! Dart and Flutter: with Flutter in the project it is its version, which is
//! the one that people know.

use super::around::formats::{json, yaml};
use super::around::language::{self, Asked, COST, Language, range, version};
use super::{Around, Does, Group, Icon, Kind, Said, Tones};
use nosh_config::Token;

const FLUTTER: Language = Language {
    tools: &["flutter"],
    vars: &["ASDF_FLUTTER_VERSION", "MISE_FLUTTER_VERSION"],
    project: &["pubspec.yaml"],
    asks: |around| {
        // fvm: `.fvmrc`, and before it `.fvm/fvm_config.json`.
        let file = around.nearest(&[".fvmrc", ".fvm/fvm_config.json"])?;
        let config = json(&around.read(&file)?);
        let found = config
            .text(&["flutter"])
            .or_else(|| config.text(&["flutterSdkVersion"]));
        version(found?).map(Asked::Exactly)
    },
    program: "flutter",
    own: |around, file| {
        let root = file.ancestors().nth(2)?;
        let tree = around.read(&root.join("bin/cache/flutter.version.json"));
        let found = tree.and_then(|t| Some(json(&t).text(&["frameworkVersion"])?.to_owned()));
        found.or_else(|| Some(around.read(&root.join("version"))?.to_string()))
    },
    ..Language::NEW
};

const DART: Language = Language {
    tools: &["dart"],
    vars: &["ASDF_DART_VERSION", "MISE_DART_VERSION"],
    project: &["pubspec.yaml"],
    ends: &["dart"],
    asks: |around| range(&pubspec(around)?, &["environment", "sdk"]),
    program: "dart",
    // `/usr/lib/dart/bin/dart`, and `/usr/lib/dart/version`.
    own: |around, file| {
        let text = around.read(&file.ancestors().nth(2)?.join("version"));
        text.map(|text| text.to_string())
    },
    ..Language::NEW
};

fn pubspec(around: &Around) -> Option<super::around::formats::Tree> {
    Some(yaml(&around.read(&around.nearest(&["pubspec.yaml"])?)?))
}

fn find(around: &Around) -> Option<Said> {
    let flutter = pubspec(around).is_some_and(|tree| {
        tree.at(&["dependencies", "flutter"]).is_some() || tree.get("flutter").is_some()
    });
    let found = flutter.then(|| language::find(around, &FLUTTER)).flatten();
    found.or_else(|| language::find(around, &DART))
}

pub const KIND: Kind = Kind {
    title: ["Dart y Flutter", "Dart and Flutter"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(find),
    icon: Icon::new("\u{e798}").plain("dart", "dart").needed(),
    tones: Tones::new(Token::Var),
    word: ["con", "with"],
    vars: &[
        "ASDF_FLUTTER_VERSION",
        "MISE_FLUTTER_VERSION",
        "ASDF_DART_VERSION",
        "MISE_DART_VERSION",
    ],
    sample: "3.24.5",
    ..Kind::NEW
};

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn flutter_when_there_is_flutter() {
        let dir = Folder::new("dart");
        dir.write(
            "app/pubspec.yaml",
            "name: olmeca\nenvironment:\n  sdk: ^3.5.0\n",
        );
        let text = |vars: &[&str]| dir.text(Piece::Dart, "app", vars);
        assert_eq!(text(&[]).as_deref(), Some("3.5.0"));
        dir.program("dart-sdk/bin/dart");
        dir.write("dart-sdk/version", "3.6.0\n");
        assert_eq!(text(&["PATH=@/dart-sdk/bin"]).as_deref(), Some("3.6.0"));
        let flutter = "name: olmeca\ndependencies:\n  flutter:\n    sdk: flutter\n";
        dir.write("app/pubspec.yaml", flutter);
        dir.program("flutter/bin/flutter");
        dir.write(
            "flutter/bin/cache/flutter.version.json",
            r#"{"frameworkVersion": "3.24.5"}"#,
        );
        assert_eq!(text(&["PATH=@/flutter/bin"]).as_deref(), Some("3.24.5"));
        dir.write("app/.fvmrc", r#"{"flutter": "3.22.0"}"#);
        assert_eq!(text(&[]).as_deref(), Some("3.22.0"));
    }
}
