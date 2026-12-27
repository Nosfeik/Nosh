//! Zig: the least version of `build.zig.zon`, or the folder of zvm and the
//! like. The one of the system does not say it in any file.

use super::around::language::{self, Asked, COST, Language, version};
use super::{Does, Group, Icon, Kind, Tones};
use nosh_config::Token;

const ZIG: Language = Language {
    tools: &["zig"],
    vars: &["ASDF_ZIG_VERSION", "MISE_ZIG_VERSION"],
    files: &[".zigversion", ".zig-version"],
    project: &["build.zig", "build.zig.zon"],
    ends: &["zig"],
    asks: |around| {
        let text = around.read(&around.nearest(&["build.zig.zon"])?)?;
        let mut lines = text.lines();
        let after = lines.find_map(|l| l.trim().strip_prefix(".minimum_zig_version"))?;
        version(after.split('"').nth(1)?).map(Asked::AtLeast)
    },
    program: "zig",
    ..Language::NEW
};

pub const KIND: Kind = Kind {
    title: ["Zig", "Zig"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(|around| language::find(around, &ZIG)),
    icon: Icon::new("\u{e6a9}").plain("zig", "zig").needed(),
    tones: Tones::new(Token::Var),
    word: ["con", "with"],
    vars: ZIG.vars,
    sample: "0.13.0",
    ..Kind::NEW
};

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn the_least_and_the_one_of_zvm() {
        let dir = Folder::new("zig");
        dir.write(
            "app/build.zig.zon",
            ".{\n    .minimum_zig_version = \"0.12.0\",\n}\n",
        );
        assert_eq!(dir.text(Piece::Zig, "app", &[]).as_deref(), Some("0.12.0"));
        dir.program(".zvm/0.13.0/zig");
        dir.link(".zvm/bin", "0.13.0");
        let text = dir.text(Piece::Zig, "app", &["PATH=@/.zvm/bin"]);
        assert_eq!(text.as_deref(), Some("0.13.0"));
    }
}
