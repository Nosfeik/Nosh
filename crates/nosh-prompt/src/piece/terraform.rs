//! The workspace of Terraform or OpenTofu in this folder, when it is not the
//! usual one.

use super::around::cloud::{COST, named};
use super::{Around, Does, Group, Icon, Kind, Said, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Terraform", "Terraform"],
    group: Group::Cloud,
    cost: COST,
    does: Does::Find(find),
    icon: Icon::new("\u{e69a}").plain("tf", "tf").needed(),
    tones: Tones::new(Token::Command),
    turn: 44,
    word: ["en", "in"],
    with: &["terraform", "tofu", "terragrunt", "tflint", "infracost"],
    vars: &["TF_WORKSPACE", "TF_DATA_DIR"],
    sample: "staging",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let name = match around.var("TF_WORKSPACE") {
        Some(name) => name.to_owned(),
        None => {
            let data = around.path(around.var("TF_DATA_DIR").unwrap_or(".terraform"));
            let text = around.read(&data.join("environment"));
            let text = text.as_deref().map(str::trim).filter(|t| !t.is_empty());
            text.unwrap_or("default").to_owned()
        }
    };
    if name == "default" && !around.always() {
        return None;
    }
    named(&name, &name)
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn the_workspace_of_the_folder() {
        let dir = Folder::new("terraform");
        dir.write("infra/main.tf", "");
        let text = |vars: &[&str]| dir.text(Piece::Terraform, "infra", vars);
        assert_eq!(text(&[]), None);
        let always = dir.says(Piece::Terraform, "infra", &[], &["show=always"]);
        assert_eq!(always.unwrap().text, "default");
        dir.write("infra/.terraform/environment", "prod\n");
        assert_eq!(text(&[]).as_deref(), Some("prod"));
        assert_eq!(text(&["TF_WORKSPACE=dev"]).as_deref(), Some("dev"));
    }
}
