//! The project of Google Cloud, and with whose account.

use super::around::cloud::{COST, folder, named};
use super::around::formats::value;
use super::{Around, Does, Group, Icon, Kind, Opt, Said, Takes, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Google Cloud", "Google Cloud"],
    group: Group::Cloud,
    cost: COST,
    does: Does::Find(find),
    icon: Icon::new("\u{f11f6}")
        .before("\u{f1a0}")
        .plain("gcp", "gcp")
        .needed(),
    tones: Tones::new(Token::Command),
    turn: 43,
    word: ["en", "in"],
    with: &[
        "gcloud",
        "gsutil",
        "bq",
        "gke-gcloud-auth-plugin",
        "firebase",
    ],
    vars: &[
        "CLOUDSDK_CONFIG",
        "CLOUDSDK_ACTIVE_CONFIG_NAME",
        "CLOUDSDK_CORE_PROJECT",
        "CLOUDSDK_CORE_ACCOUNT",
        "GOOGLE_CLOUD_PROJECT",
    ],
    options: &[Opt::new(
        "account",
        ["Cuenta", "Account"],
        Takes::Flag,
        "false",
    )],
    sample: "olmeca-lab",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let folder = folder(around, "CLOUDSDK_CONFIG", ".config/gcloud");
    let active = || around.read(&folder.join("active_config"));
    let name = around.var("CLOUDSDK_ACTIVE_CONFIG_NAME").map(str::to_owned);
    let name = name.or_else(|| Some(active()?.trim().to_owned()));
    let name = name.filter(|n| !n.is_empty() && !n.contains('/'));
    let file = format!(
        "configurations/config_{}",
        name.as_deref().unwrap_or("default")
    );
    let text = around.read(&folder.join(file)).unwrap_or_default();
    let of = |var: &str, name: &str| {
        let said = around.var(var).map(str::to_owned);
        said.or_else(|| value(&text, "core", name))
    };
    let project = of("CLOUDSDK_CORE_PROJECT", "project");
    let project = project.or_else(|| around.var("GOOGLE_CLOUD_PROJECT").map(str::to_owned));
    let account = of("CLOUDSDK_CORE_ACCOUNT", "account").filter(|_| around.on("account"));
    match (project, account) {
        (Some(project), Some(account)) => named(&format!("{project} {account}"), &project),
        (Some(one), None) | (None, Some(one)) => named(&one, &one),
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn the_configuration_in_use() {
        let dir = Folder::new("gcloud");
        let says = |vars: &[&str], own: &[&str]| {
            dir.says(Piece::Gcloud, ".", vars, own)
                .map(|said| said.text)
        };
        assert_eq!(says(&[], &[]), None);
        let folder = ".config/gcloud";
        dir.write(&format!("{folder}/active_config"), "lab");
        let text = "[core]\naccount = ana@olmeca.example\nproject = olmeca-lab\n";
        dir.write(&format!("{folder}/configurations/config_lab"), text);
        assert_eq!(says(&[], &[]).as_deref(), Some("olmeca-lab"));
        let both = says(&[], &["account=true"]);
        assert_eq!(both.as_deref(), Some("olmeca-lab ana@olmeca.example"));
        let other = says(&["CLOUDSDK_CORE_PROJECT=olmeca-prod"], &[]);
        assert_eq!(other.as_deref(), Some("olmeca-prod"));
    }
}
