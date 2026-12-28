//! The stack of Pulumi in use in this project.

use super::around::cloud::{COST, folder, named};
use super::around::formats::{json, yaml};
use super::{Around, Does, Group, Icon, Kind, Said, Tones};
use nosh_config::Token;
use std::path::Path;

pub const KIND: Kind = Kind {
    title: ["Pulumi", "Pulumi"],
    group: Group::Cloud,
    cost: COST,
    does: Does::Find(find),
    icon: Icon::new("\u{f1b3}").plain("pu", "pu").needed(),
    tones: Tones::new(Token::Command),
    turn: 44,
    word: ["en", "in"],
    with: &["pulumi"],
    vars: &["PULUMI_STACK", "PULUMI_HOME"],
    sample: "olmeca/web/dev",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    if let Some(stack) = around.var("PULUMI_STACK") {
        return named(stack, last(stack));
    }
    let file = around.nearest(&["Pulumi.yaml", "Pulumi.yml", "Pulumi.json"])?;
    let project = yaml(&around.read(&file)?);
    let name = project.text(&["name"]).filter(|name| !name.contains('/'))?;
    // It keeps the one in use in a file named after the project and its path.
    let path = digest(&file)?;
    let folder = folder(around, "PULUMI_HOME", ".pulumi").join("workspaces");
    let text = around.read(&folder.join(format!("{name}-{path}-workspace.json")))?;
    let workspace = json(&text);
    let stack = workspace.text(&["stack"])?;
    named(stack, last(stack))
}

/// `dev` out of `organization/olmeca/dev`.
fn last(stack: &str) -> &str {
    stack.rsplit('/').next().unwrap_or(stack)
}

/// The SHA-1 of a path, as Pulumi names its files.
fn digest(path: &Path) -> Option<String> {
    use std::os::unix::ffi::OsStrExt;
    let mut hasher = gix::hash::hasher(gix::hash::Kind::Sha1);
    hasher.update(path.as_os_str().as_bytes());
    Some(hasher.try_finalize().ok()?.to_string())
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use super::*;
    use nosh_config::section::Piece;

    #[test]
    fn the_stack_in_use() {
        let abc = digest(Path::new("abc")).unwrap();
        assert_eq!(abc, "a9993e364706816aba3e25717850c26c9cd0d89d");
        let dir = Folder::new("pulumi");
        dir.write("infra/Pulumi.yaml", "name: web\nruntime: go\n");
        assert_eq!(dir.text(Piece::Pulumi, "infra", &[]), None);
        let path = digest(&dir.at("infra/Pulumi.yaml")).unwrap();
        let file = format!(".pulumi/workspaces/web-{path}-workspace.json");
        dir.write(&file, r#"{"stack": "olmeca/web/dev"}"#);
        let said = dir.says(Piece::Pulumi, "infra", &[], &[]).unwrap();
        assert_eq!(said.text, "olmeca/web/dev");
        assert_eq!(said.short.as_deref(), Some("dev"));
        let text = dir.text(Piece::Pulumi, ".", &["PULUMI_STACK=lab"]);
        assert_eq!(text.as_deref(), Some("lab"));
    }
}
