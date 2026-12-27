//! The file of credentials that the libraries of Google use: whose it is.
//! From it, only the names; its key is not looked at nor kept.

use super::around::cloud::{COST, named};
use super::around::formats::json;
use super::{Around, Does, Group, Icon, Kind, Said, State, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Credenciales de Google", "Google credentials"],
    group: Group::Cloud,
    cost: COST,
    does: Does::Find(find),
    icon: Icon::new("\u{f084}").plain("⚿", "cred").needed(),
    tones: Tones::new(Token::Command),
    turn: 41,
    word: ["como", "as"],
    with: &[
        "terraform",
        "tofu",
        "terragrunt",
        "pulumi",
        "gcloud",
        "gsutil",
        "bq",
    ],
    vars: &["GOOGLE_APPLICATION_CREDENTIALS"],
    sample: "deploy@olmeca-lab",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let file = around.path(around.var("GOOGLE_APPLICATION_CREDENTIALS")?);
    let name = file.file_name()?.to_string_lossy().into_owned();
    let Some(text) = around.glance(&file) else {
        // It points to nothing: whatever needs it will fail.
        return named(&name, &name).map(|said| said.state(State::Attention));
    };
    let tree = json(&text);
    // `deploy@olmeca-lab.iam.gserviceaccount.com`.
    let mail = tree.text(&["client_email"]);
    let who = mail.map(|mail| mail.trim_end_matches(".iam.gserviceaccount.com"));
    let who = who
        .or_else(|| tree.text(&["quota_project_id"]))
        .unwrap_or(&name);
    named(who, who.split('@').next().unwrap_or(who))
}

#[cfg(test)]
mod tests {
    use super::super::State;
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn whose_it_is() {
        let dir = Folder::new("googlecred");
        let says = |vars: &[&str]| dir.says(Piece::Googlecred, ".", vars, &[]);
        assert_eq!(says(&[]), None);
        let var = ["GOOGLE_APPLICATION_CREDENTIALS=~/sa.json"];
        let said = says(&var).unwrap();
        assert_eq!(
            (said.text.as_str(), said.state),
            ("sa.json", State::Attention)
        );
        dir.write("sa.json", r#"{"type": "service_account", "client_email": "deploy@olmeca-lab.iam.gserviceaccount.com"}"#);
        let said = says(&var).unwrap();
        assert_eq!(said.text, "deploy@olmeca-lab");
        assert_eq!(said.state, State::Normal);
    }
}
