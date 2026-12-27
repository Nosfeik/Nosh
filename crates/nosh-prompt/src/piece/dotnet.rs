//! .NET: the SDK that `global.json` asks for, or the newest one installed,
//! each in a folder with its version.

use super::around::formats::json;
use super::around::language::{self, Asked, COST, Language, version};
use super::{Does, Group, Icon, Kind, Tones};
use nosh_config::Token;

const DOTNET: Language = Language {
    tools: &["dotnet", "dotnet-core"],
    vars: &["ASDF_DOTNET_VERSION", "MISE_DOTNET_VERSION"],
    project: &["global.json", "Directory.Build.props", "project.json"],
    ends: &["csproj", "fsproj", "vbproj", "sln", "slnx"],
    asks: |around| {
        let global = json(&around.read(&around.nearest(&["global.json"])?)?);
        // By default it takes a later patch, not a later version.
        let found = version(global.text(&["sdk", "version"])?)?;
        Some(match global.text(&["sdk", "rollForward"]) {
            Some("disable") => Asked::Exactly(found),
            _ => Asked::AtLeast(found),
        })
    },
    program: "dotnet",
    own: |_, file| {
        let folders = std::fs::read_dir(file.parent()?.join("sdk")).ok()?;
        let found = folders.take(64).flatten().filter_map(|folder| {
            let name = folder.file_name().into_string().ok()?;
            let parts: Option<Vec<u32>> = name.split('.').map(|p| p.parse().ok()).collect();
            Some((parts?, name))
        });
        found.max().map(|(_, name)| name)
    },
    ..Language::NEW
};

pub const KIND: Kind = Kind {
    title: [".NET", ".NET"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(|around| language::find(around, &DOTNET)),
    icon: Icon::new("\u{e77f}").plain("net", "net").needed(),
    tones: Tones::new(Token::Var),
    word: ["con", "with"],
    vars: DOTNET.vars,
    sample: "9.0.101",
    ..Kind::NEW
};

#[cfg(test)]
mod tests {
    use super::super::State;
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn the_newest_sdk() {
        let dir = Folder::new("dotnet");
        dir.write("app/web.csproj", "");
        dir.program("share/dotnet/dotnet");
        for sdk in ["8.0.404", "9.0.101", "10.0.100-rc.1", "x"] {
            dir.write(&format!("share/dotnet/sdk/{sdk}/x"), "");
        }
        dir.link("bin/dotnet", "../share/dotnet/dotnet");
        let says = || {
            dir.says(Piece::Dotnet, "app", &["PATH=@/bin"], &[])
                .unwrap()
        };
        assert_eq!(says().text, "9.0.101");
        dir.write(
            "app/global.json",
            "{ // sdk\n \"sdk\": {\"version\": \"9.0.200\"} }",
        );
        assert_eq!(says().state, State::Attention);
        assert_eq!(
            dir.text(Piece::Dotnet, "app", &[]).as_deref(),
            Some("9.0.200")
        );
    }
}
