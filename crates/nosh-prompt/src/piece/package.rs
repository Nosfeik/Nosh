//! The version of the project itself, from the file that describes it.

use super::around::formats::{Tree, json, value, yaml};
use super::around::language::COST;
use super::{Around, Does, Group, Icon, Kind, Opt, Said, Takes, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Versión del proyecto", "Version of the project"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(find),
    icon: Icon::new("\u{f487}")
        .plain("▣", "")
        .called(["proyecto", "project"])
        .needed(),
    tones: Tones::new(Token::String),
    turn: 12,
    row: Some(12),
    word: ["es", "is"],
    options: &[Opt::new("name", ["Nombre", "Name"], Takes::Flag, "false")],
    sample: "1.4.0",
    ..Kind::NEW
};

/// What a project says of itself: its name and its version.
type Own = (Option<String>, Option<String>);

/// How to read a file.
type Read = fn(&str) -> Own;

const FILES: &[(&str, Read)] = &[
    ("package.json", |text| of_tree(&json(text))),
    ("Cargo.toml", |text| {
        let own = |name| value(text, "package", name);
        // `version.workspace = true` has it in the folder of all of them.
        let all = || value(text, "workspace.package", "version");
        (own("name"), own("version").or_else(all))
    }),
    ("pyproject.toml", |text| {
        let own = |name| value(text, "project", name).or_else(|| value(text, "tool.poetry", name));
        (own("name"), own("version"))
    }),
    ("setup.cfg", |text| {
        let own = |name| value(text, "metadata", name);
        (own("name"), own("version"))
    }),
    ("composer.json", |text| of_tree(&json(text))),
    ("pubspec.yaml", |text| of_tree(&yaml(text))),
    ("Chart.yaml", |text| of_tree(&yaml(text))),
    ("mix.exs", |text| {
        let mut lines = text.lines();
        let after = lines.find_map(|line| line.trim().strip_prefix("version:"));
        (
            None,
            after.and_then(|a| a.split('"').nth(1)).map(str::to_owned),
        )
    }),
    ("build.zig.zon", |text| {
        let mut lines = text.lines();
        let after = lines.find_map(|line| line.trim().strip_prefix(".version"));
        (
            None,
            after.and_then(|a| a.split('"').nth(1)).map(str::to_owned),
        )
    }),
    ("pom.xml", |text| {
        (maven(text, "artifactId"), maven(text, "version"))
    }),
    ("gradle.properties", |text| {
        (None, value(text, "", "version"))
    }),
];

fn of_tree(tree: &Tree) -> Own {
    let own = |name: &str| tree.text(&[name]).map(str::to_owned);
    (own("name"), own("version"))
}

/// What is directly in `<project>`, not in its parent or in what it uses.
fn maven(text: &str, name: &str) -> Option<String> {
    let mut deep = 0_usize;
    let mut rest = text;
    while let Some((_, after)) = rest.split_once('<') {
        if let Some(after) = after.strip_prefix("!--") {
            rest = after.split_once("-->")?.1;
            continue;
        }
        let (tag, after) = after.split_once('>')?;
        rest = after;
        if tag.starts_with(['?', '!']) || tag.ends_with('/') {
            continue;
        }
        if tag.starts_with('/') {
            deep = deep.saturating_sub(1);
            continue;
        }
        deep += 1;
        if deep == 2 && tag == name {
            return Some(after.split('<').next()?.trim().to_owned());
        }
    }
    None
}

fn find(around: &Around) -> Option<Said> {
    for folder in around.cwd().ancestors() {
        // What is in the home is not of all that is in it.
        if folder == around.home() {
            break;
        }
        for (name, read) in FILES {
            let Some(text) = around.read(&folder.join(name)) else {
                continue;
            };
            let (name, version) = read(&text);
            // `0.0.0` and `${revision}` are not one.
            let good = |v: &String| {
                v.starts_with(|c: char| c.is_ascii_digit())
                    && !v.trim_matches(['0', '.']).is_empty()
            };
            let Some(version) = version.filter(good) else {
                continue;
            };
            let version: String = version.chars().take(24).collect();
            return Some(match name.filter(|_| around.on("name")) {
                Some(name) => {
                    let name = name.rsplit('/').next().unwrap_or_default();
                    Said::new(format!("{} {version}", crate::text::middle(name, 24))).short(version)
                }
                None => Said::new(version),
            });
        }
        // Over the repository there is another project.
        if folder.join(".git").exists() {
            break;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::around::formats::tests::{Dice, broken};
    use super::super::around::tests::Folder;
    use super::*;
    use nosh_config::section::Piece;

    const POM: &str = "<?xml version=\"1.0\"?>\n<!-- <version>9</version> -->\n<project>\n<parent><version>3</version></parent>\n<artifactId>olmeca</artifactId>\n<version>1.2-SNAPSHOT</version></project>";

    #[test]
    fn every_file_that_says_it() {
        for (file, text, found) in [
            (
                "package.json",
                r#"{"name": "@x/web", "version": "1.4.0"}"#,
                Some("1.4.0"),
            ),
            (
                "Cargo.toml",
                "[package]\nname = \"x\"\nversion = \"0.2.0\"\n",
                Some("0.2.0"),
            ),
            (
                "Cargo.toml",
                "[workspace.package]\nversion = \"0.3.0\"\n",
                Some("0.3.0"),
            ),
            (
                "pyproject.toml",
                "[tool.poetry]\nversion = \"2.1\"\n",
                Some("2.1"),
            ),
            (
                "pyproject.toml",
                "[project]\nversion = \"3.1\"\n",
                Some("3.1"),
            ),
            (
                "setup.cfg",
                "[metadata]\nname = x\nversion = 1.1\n",
                Some("1.1"),
            ),
            (
                "pubspec.yaml",
                "name: x\nversion: 1.0.0+3\n",
                Some("1.0.0+3"),
            ),
            ("mix.exs", "[\n version: \"0.1.0\",\n", Some("0.1.0")),
            (
                "build.zig.zon",
                ".{ .name = .x,\n .version = \"0.4.0\",\n",
                Some("0.4.0"),
            ),
            ("pom.xml", POM, Some("1.2-SNAPSHOT")),
            (
                "gradle.properties",
                "org.gradle.x=1\nversion=4.0\n",
                Some("4.0"),
            ),
            ("package.json", r#"{"version": "0.0.0"}"#, None),
            ("package.json", "{\"version\": [", None),
        ] {
            let dir = Folder::new("package");
            dir.write(&format!("app/{file}"), text);
            dir.write("app/src/x", "");
            let said = dir.text(Piece::Package, "app/src", &[]);
            assert_eq!(said.as_deref(), found, "{file}: {text}");
        }
        let dir = Folder::new("package");
        dir.write("package.json", r#"{"version": "9.9.9"}"#);
        dir.write("lib/.git/HEAD", "");
        dir.write("lib/x/y", "");
        assert_eq!(dir.text(Piece::Package, "lib/x", &[]), None);
        dir.write(
            "app/package.json",
            r#"{"name": "@x/web", "version": "1.4.0"}"#,
        );
        let said = dir
            .says(Piece::Package, "app", &[], &["name=true"])
            .unwrap();
        assert_eq!(
            (said.text.as_str(), said.short.as_deref()),
            ("web 1.4.0", Some("1.4.0"))
        );
    }

    #[test]
    fn garbage() {
        let mut dice = Dice(99);
        for _ in 0..4000 {
            let text = broken(POM, &mut dice);
            for (_, read) in FILES {
                let _ = read(&text);
            }
        }
    }
}
