//! The folder whose variables direnv has loaded, or that there is an `.envrc`
//! here that it has not: nobody has allowed it yet, or somebody changed it.

use super::{Around, Cost, Does, Group, Icon, Kind, Opt, Said, State, Takes, Tones};
use nosh_config::Token;
use std::path::Path;

pub const KIND: Kind = Kind {
    title: ["direnv", "direnv"],
    group: Group::Shell,
    cost: Cost::File,
    does: Does::Find(find),
    icon: Icon::new("\u{f1de}").plain("env", "env").needed(),
    tones: Tones::new(Token::Var),
    turn: 12,
    row: Some(12),
    word: ["con", "with"],
    // `DIRENV_DIFF` has the values too, and nobody needs them here.
    vars: &["DIRENV_DIR"],
    options: &[Opt::new(
        "blocked",
        ["Sin permitir", "Not allowed"],
        Takes::Flag,
        "true",
    )],
    sample: "olmeca",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let name = |folder: &Path| Some(folder.file_name()?.to_string_lossy().into_owned());
    if let Some(folder) = around.var("DIRENV_DIR") {
        // A `-` goes before it.
        let folder = Path::new(folder.strip_prefix('-').unwrap_or(folder));
        return Some(Said::new(name(folder).unwrap_or_else(|| "/".to_owned())));
    }
    if !around.on("blocked") {
        return None;
    }
    let file = around.up(".envrc")?;
    // Without direnv it is a file like any other.
    around.program("direnv")?;
    Some(Said::new(name(file.parent()?)?).state(State::Attention))
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::says;
    use super::*;
    use nosh_config::section::Piece;

    #[test]
    fn loaded_or_not() {
        let dir = std::env::temp_dir().join(format!("nosh-direnv-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("app/src")).unwrap();
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("bin/direnv"), "").unwrap();
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(dir.join("bin/direnv"), mode).unwrap();
        let path = format!("PATH={}", dir.join("bin").display());
        let look = |vars: &[&str], own: &[&str]| {
            says(Piece::Direnv, &dir.join("app/src"), vars, own).map(|s| (s.text, s.state))
        };
        let app = |state| Some(("app".to_owned(), state));
        assert_eq!(look(&[&path], &[]), None);
        std::fs::write(dir.join("app/.envrc"), "export A=1\n").unwrap();
        assert_eq!(look(&[&path], &[]), app(State::Attention));
        assert_eq!(look(&[&path], &["blocked=false"]), None);
        assert_eq!(look(&["PATH=/nowhere"], &[]), None);
        let loaded = format!("DIRENV_DIR=-{}", dir.join("app").display());
        assert_eq!(look(&[&loaded], &[]), app(State::Normal));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
