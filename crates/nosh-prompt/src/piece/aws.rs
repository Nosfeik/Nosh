//! The profile of AWS and its region. Of the settings of AWS only `config` is
//! read, never the file of credentials.

use super::around::cloud::{COST, folder, named};
use super::around::formats::value;
use super::{Around, Does, Group, Icon, Kind, Opt, Said, Takes, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["AWS", "AWS"],
    group: Group::Cloud,
    cost: COST,
    does: Does::Find(find),
    icon: Icon::new("\u{e7ad}").plain("aws", "aws").needed(),
    tones: Tones::new(Token::Command),
    turn: 43,
    word: ["con", "with"],
    with: &[
        "aws",
        "aws-vault",
        "awless",
        "cdk",
        "sam",
        "copilot",
        "eksctl",
        "terraform",
        "tofu",
        "terragrunt",
        "pulumi",
        "pacu",
        "prowler",
        "cloudfox",
        "s3scanner",
    ],
    vars: &[
        "AWS_VAULT",
        "AWSUME_PROFILE",
        "AWS_PROFILE",
        "AWS_DEFAULT_PROFILE",
        "AWS_REGION",
        "AWS_DEFAULT_REGION",
        "AWS_CONFIG_FILE",
    ],
    options: &[Opt::new(
        "region",
        ["Región", "Region"],
        Takes::Flag,
        "true",
    )],
    sample: "olmeca-dev eu-west-1",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let vars = [
        "AWS_VAULT",
        "AWSUME_PROFILE",
        "AWS_PROFILE",
        "AWS_DEFAULT_PROFILE",
    ];
    let said = vars.iter().find_map(|name| around.var(name));
    let region = ["AWS_REGION", "AWS_DEFAULT_REGION"]
        .iter()
        .find_map(|name| around.var(name));
    let file = folder(around, "AWS_CONFIG_FILE", ".aws/config");
    let text = around.glance(&file);
    if said.is_none() && region.is_none() && text.is_none() {
        return None;
    }
    let profile = said.unwrap_or("default");
    let region = region.map(str::to_owned).or_else(|| {
        let section = match profile {
            "default" => "default".to_owned(),
            name => format!("profile {name}"),
        };
        value(text.as_deref()?, &section, "region")
    });
    match region.filter(|_| around.on("region")) {
        Some(region) => named(&format!("{profile} {region}"), profile),
        None => named(profile, profile),
    }
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn the_profile_and_its_region() {
        let dir = Folder::new("aws");
        let says = |vars: &[&str]| dir.text(Piece::Aws, ".", vars);
        assert_eq!(says(&[]), None);
        dir.write(".aws/config", "[default]\nregion = us-east-1\n[profile olmeca-prod]\nregion=eu-west-1 \nsso_session = x\n");
        assert_eq!(says(&[]).as_deref(), Some("default us-east-1"));
        let prod = says(&["AWS_PROFILE=olmeca-prod"]);
        assert_eq!(prod.as_deref(), Some("olmeca-prod eu-west-1"));
        let other = says(&[
            "AWS_PROFILE=olmeca-prod",
            "AWS_REGION=sa-east-1",
            "AWS_VAULT=lab",
        ]);
        assert_eq!(other.as_deref(), Some("lab sa-east-1"));
        let own = dir.says(Piece::Aws, ".", &["AWS_PROFILE=x"], &["region=false"]);
        assert_eq!(own.unwrap().text, "x");
    }
}
