//! Haskell: the snapshot of Stack, the compiler that Cabal asks for, or the
//! GHC of ghcup, whose links say its version.

use super::around::formats::yaml;
use super::around::language::{self, Asked, COST, Language, version};
use super::{Does, Group, Icon, Kind, Tones};
use nosh_config::Token;

const HASKELL: Language = Language {
    tools: &["haskell", "ghc"],
    vars: &["ASDF_HASKELL_VERSION", "MISE_HASKELL_VERSION"],
    files: &[".ghc-version"],
    project: &["stack.yaml", "cabal.project", "package.yaml"],
    ends: &["cabal", "hs"],
    asks: |around| {
        let file = around.nearest(&["stack.yaml", "cabal.project"])?;
        let text = around.read(&file)?;
        if file.ends_with("cabal.project") {
            let mut lines = text.lines();
            let after = lines.find_map(|line| line.trim().strip_prefix("with-compiler:"))?;
            return version(after).map(Asked::Exactly);
        }
        let stack = yaml(&text);
        // `lts-22.43`: a name, which says more than its number.
        let found = ["compiler", "snapshot", "resolver"]
            .iter()
            .find_map(|key| stack.text(&[key]))?;
        if let Some(number) = found.strip_prefix("ghc-") {
            return version(number).map(Asked::Exactly);
        }
        let name: String = found.rsplit('/').next()?.chars().take(24).collect();
        Some(Asked::Exactly(name))
    },
    program: "ghc",
    own: |_, file| {
        // `~/.ghcup/bin/ghc` ends in `ghc-9.4.8`.
        Some(file.file_name()?.to_str()?.strip_prefix("ghc-")?.to_owned())
    },
};

pub const KIND: Kind = Kind {
    title: ["Haskell", "Haskell"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(|around| language::find(around, &HASKELL)),
    icon: Icon::new("\u{e777}").plain("λ", "hs").needed(),
    tones: Tones::new(Token::Var),
    word: ["con", "with"],
    vars: HASKELL.vars,
    sample: "9.4.8",
    ..Kind::NEW
};

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn stack_cabal_and_ghcup() {
        let dir = Folder::new("haskell");
        let text = |vars: &[&str]| dir.text(Piece::Haskell, "app", vars);
        dir.write(
            "app/stack.yaml",
            "# x\nresolver: lts-22.43\npackages:\n- .\n",
        );
        assert_eq!(text(&[]).as_deref(), Some("lts-22.43"));
        dir.write(
            "app/stack.yaml",
            "snapshot: lts-22.43\ncompiler: ghc-9.6.6\n",
        );
        assert_eq!(text(&[]).as_deref(), Some("9.6.6"));
        std::fs::remove_file(dir.at("app/stack.yaml")).unwrap();
        dir.write(
            "app/cabal.project",
            "packages: .\nwith-compiler: ghc-9.4.8\n",
        );
        assert_eq!(text(&[]).as_deref(), Some("9.4.8"));
        dir.program(".ghcup/ghc/9.4.8/bin/ghc-9.4.8");
        dir.link(".ghcup/bin/ghc", "../ghc/9.4.8/bin/ghc-9.4.8");
        assert_eq!(text(&["PATH=@/.ghcup/bin"]).as_deref(), Some("9.4.8"));
    }
}
