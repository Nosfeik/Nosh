//! The subscription of Azure in use, by its name.

use super::around::cloud::{COST, folder, named};
use super::around::formats::{json, value};
use super::{Around, Does, Group, Icon, Kind, Said, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Azure", "Azure"],
    group: Group::Cloud,
    cost: COST,
    does: Does::Find(find),
    icon: Icon::new("\u{ebd8}").plain("az", "az").needed(),
    tones: Tones::new(Token::Command),
    turn: 43,
    word: ["en", "in"],
    with: &[
        "az",
        "azd",
        "func",
        "terraform",
        "tofu",
        "terragrunt",
        "pulumi",
        "roadrecon",
    ],
    vars: &["AZURE_CONFIG_DIR", "AZURE_DEFAULTS_GROUP"],
    sample: "Olmeca Dev",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let folder = folder(around, "AZURE_CONFIG_DIR", ".azure");
    let profile = json(&around.glance(&folder.join("azureProfile.json"))?);
    let all = profile.get("subscriptions")?.each();
    // `az account set` writes it in both; the one of the cloud goes first.
    let chosen = around
        .glance(&folder.join("clouds.config"))
        .and_then(|text| {
            let cloud = around.glance(&folder.join("config"));
            let cloud = cloud.and_then(|text| value(&text, "cloud", "name"));
            value(
                &text,
                cloud.as_deref().unwrap_or("AzureCloud"),
                "subscription",
            )
        });
    let chosen = all.iter().find(|one| {
        let id = one.text(&["id"]);
        id.is_some() && id == chosen.as_deref()
    });
    let usual = || {
        all.iter()
            .find(|one| one.text(&["isDefault"]) == Some("true"))
    };
    let name = chosen.or_else(usual)?.text(&["name"])?;
    match around.var("AZURE_DEFAULTS_GROUP") {
        Some(group) => named(&format!("{name}/{group}"), name),
        None => named(name, name),
    }
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn the_subscription_in_use() {
        let dir = Folder::new("azure");
        let text = |vars: &[&str]| dir.text(Piece::Azure, ".", vars);
        assert_eq!(text(&[]), None);
        // It starts with a mark of its own.
        let profile = "\u{feff}{\"subscriptions\": [{\"id\": \"1\", \"name\": \"Olmeca Dev\", \"isDefault\": false}, {\"id\": \"2\", \"name\": \"Olmeca Prod\", \"isDefault\": true}]}";
        dir.write(".azure/azureProfile.json", profile);
        assert_eq!(text(&[]).as_deref(), Some("Olmeca Prod"));
        dir.write(".azure/clouds.config", "[AzureCloud]\nsubscription = 1\n");
        assert_eq!(text(&[]).as_deref(), Some("Olmeca Dev"));
        let group = text(&["AZURE_DEFAULTS_GROUP=web"]);
        assert_eq!(group.as_deref(), Some("Olmeca Dev/web"));
    }
}
