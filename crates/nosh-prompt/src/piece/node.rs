//! Node: what the project asks for in `.nvmrc`, `.node-version` or
//! `package.json`, and the one of nvm, fnm, asdf or the system that would run.

use super::around::formats::json;
use super::around::language::{self, COST, Language, defined, range};
use super::{Does, Group, Icon, Kind, Tones};
use nosh_config::Token;

const NODE: Language = Language {
    tools: &["nodejs", "node"],
    vars: &["NODENV_VERSION", "ASDF_NODEJS_VERSION", "MISE_NODE_VERSION"],
    files: &[".nvmrc", ".node-version"],
    project: &["package.json"],
    asks: |around| {
        let package = json(&around.read(&around.nearest(&["package.json"])?)?);
        range(&package, &["volta", "node"]).or_else(|| range(&package, &["engines", "node"]))
    },
    program: "node",
    own: |around, file| {
        // Installed with its headers, as nvm and Arch do.
        let header = file.ancestors().nth(2)?.join("include/node/node_version.h");
        let text = around.read(&header)?;
        let part = |name: &str| defined(&text, &format!("NODE_{name}_VERSION"));
        Some([part("MAJOR")?, part("MINOR")?, part("PATCH")?].join("."))
    },
    ..Language::NEW
};

pub const KIND: Kind = Kind {
    title: ["Node", "Node"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(|around| language::find(around, &NODE)),
    icon: Icon::new("\u{e718}").plain("node", "node").needed(),
    tones: Tones::new(Token::Var),
    word: ["con", "with"],
    vars: NODE.vars,
    sample: "22.3.0",
    ..Kind::NEW
};

#[cfg(test)]
mod tests {
    use super::super::State;
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn the_one_that_would_run() {
        let dir = Folder::new("node");
        dir.write("app/src/x", "");
        let says = |vars: &[&str], own: &[&str]| dir.says(Piece::Node, "app/src", vars, own);
        let text = |vars: &[&str]| says(vars, &[]).map(|s| s.text);
        dir.program(".nvm/versions/node/v20.1.0/bin/node");
        let path = ["PATH=@/.nvm/versions/node/v20.1.0/bin"];
        assert_eq!(text(&path), None, "not a project of node");
        let always = says(&path, &["show=always"]).unwrap();
        assert_eq!(
            (always.text.as_str(), always.short.as_deref()),
            ("20.1.0", Some("20.1"))
        );
        // Something in the home does not make all of it a project.
        dir.write("package.json", "{}");
        assert_eq!(text(&path), None);

        dir.write("app/package.json", r#"{"engines": {"node": ">=18"}}"#);
        assert_eq!(text(&[]).as_deref(), Some("18"));
        assert_eq!(text(&path).as_deref(), Some("20.1.0"));
        // The project wants another one.
        dir.write("app/.nvmrc", "v22.3.0\n");
        assert_eq!(text(&[]).as_deref(), Some("22.3.0"));
        assert_eq!(says(&path, &[]).unwrap().state, State::Attention);
        assert_eq!(text(&["NODENV_VERSION=21.0.0"]).as_deref(), Some("21.0.0"));
        // A manager that decides each time says nothing by its path.
        dir.program(".asdf/shims/node");
        assert_eq!(text(&["PATH=@/.asdf/shims"]).as_deref(), Some("22.3.0"));
        assert!(!dir.at(".asdf/shims/node.ran").exists(), "it was run");
        // The headers of an installed one.
        dir.program("usr/bin/node");
        let header = "#define NODE_MAJOR_VERSION 22\n#define NODE_MINOR_VERSION 9\n#define NODE_PATCH_VERSION 1\n";
        dir.write("usr/include/node/node_version.h", header);
        assert_eq!(text(&["PATH=@/usr/bin"]).as_deref(), Some("22.9.1"));
    }
}
