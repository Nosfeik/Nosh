//! The machine `docker` talks to, when it is not this one.

use super::around::cloud::{COST, folder, named};
use super::around::formats::json;
use super::{Around, Does, Group, Icon, Kind, Said, Tones};
use nosh_config::Token;

pub const KIND: Kind = Kind {
    title: ["Docker", "Docker"],
    group: Group::Cloud,
    cost: COST,
    does: Does::Find(find),
    icon: Icon::new("\u{f308}").plain("dk", "dk").needed(),
    tones: Tones::new(Token::Command),
    turn: 42,
    word: ["en", "in"],
    with: &[
        "docker",
        "docker-compose",
        "docker-buildx",
        "lazydocker",
        "exegol",
        "dive",
        "ctop",
    ],
    vars: &["DOCKER_HOST", "DOCKER_CONTEXT", "DOCKER_CONFIG"],
    sample: "lab",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    // In the order docker itself looks at them.
    if let Some(host) = around.var("DOCKER_HOST") {
        let name = host.split_once("://").map_or(host, |(_, rest)| rest);
        let name = name.rsplit_once('@').map_or(name, |(_, host)| host);
        return named(name, name);
    }
    let name = match around.var("DOCKER_CONTEXT") {
        Some(name) => name.to_owned(),
        None => {
            // It can have passwords of registries.
            let text =
                around.glance(&folder(around, "DOCKER_CONFIG", ".docker").join("config.json"));
            let config = json(&text.unwrap_or_default());
            config
                .text(&["currentContext"])
                .unwrap_or("default")
                .to_owned()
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
    fn where_docker_talks_to() {
        let dir = Folder::new("docker");
        let text = |vars: &[&str]| dir.text(Piece::Docker, ".", vars);
        assert_eq!(text(&[]), None);
        dir.write(
            ".docker/config.json",
            r#"{"auths": {"x": {"auth": "eA=="}}, "currentContext": "lab"}"#,
        );
        assert_eq!(text(&[]).as_deref(), Some("lab"));
        assert_eq!(text(&["DOCKER_CONTEXT=prod"]).as_deref(), Some("prod"));
        let host = text(&["DOCKER_HOST=tcp://10.10.11.42:2376"]);
        assert_eq!(host.as_deref(), Some("10.10.11.42:2376"));
        assert_eq!(text(&["DOCKER_CONTEXT=default"]), None);
    }
}
