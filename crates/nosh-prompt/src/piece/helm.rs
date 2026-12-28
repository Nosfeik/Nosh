//! The chart of this folder: its name and its version.

use super::around::cloud::{COST, named};
use super::around::formats::yaml;
use super::{Around, Does, Group, Icon, Kind, Said, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Helm", "Helm"],
    group: Group::Cloud,
    cost: COST,
    does: Does::Find(find),
    icon: Icon::new("\u{f0833}")
        .before("⎈")
        .plain("⎈", "helm")
        .needed(),
    tones: Tones::new(Token::Command),
    turn: 41,
    word: ["con", "with"],
    with: &["helm", "helmfile", "ct"],
    sample: "olmeca 0.3.1",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let chart = yaml(&around.read(&around.nearest(&["Chart.yaml"])?)?);
    let name = chart.text(&["name"])?;
    match chart.text(&["version"]) {
        Some(version) => named(&format!("{name} {version}"), name),
        None => named(name, name),
    }
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn the_chart_here() {
        let dir = Folder::new("helm");
        assert_eq!(dir.text(Piece::Helm, ".", &[]), None);
        dir.write(
            "olmeca/Chart.yaml",
            "apiVersion: v2\nname: olmeca\nversion: 0.3.1 # x\n",
        );
        dir.write("olmeca/templates/x", "");
        let text = dir.text(Piece::Helm, "olmeca/templates", &[]);
        assert_eq!(text.as_deref(), Some("olmeca 0.3.1"));
    }
}
