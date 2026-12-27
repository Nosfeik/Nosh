//! Perl, of plenv, perlbrew, asdf or the system, which has a folder with its
//! version.

use super::around::language::{self, COST, Language, version};
use super::{Does, Group, Icon, Kind, Tones};
use nosh_config::Token;

const PERL: Language = Language {
    tools: &["perl"],
    vars: &[
        "PLENV_VERSION",
        "PERLBREW_PERL",
        "ASDF_PERL_VERSION",
        "MISE_PERL_VERSION",
    ],
    files: &[".perl-version"],
    project: &[
        "cpanfile",
        "Makefile.PL",
        "Build.PL",
        "META.json",
        "META.yml",
    ],
    ends: &["pl", "pm"],
    program: "perl",
    own: |around, file| {
        let root = file.ancestors().nth(2)?;
        // The managers say it in the path.
        if around.home() != root && file.starts_with(around.home()) {
            return None;
        }
        let folders = ["lib/perl5", "share/perl"];
        let names = folders
            .iter()
            .filter_map(|f| std::fs::read_dir(root.join(f)).ok());
        let found = names
            .flat_map(|files| files.take(64).flatten())
            .filter_map(|file| {
                let name = file.file_name().into_string().ok()?;
                let parts: Option<Vec<u32>> = name.split('.').map(|p| p.parse().ok()).collect();
                Some((parts.filter(|p| p.len() > 1)?, name))
            });
        found.max().and_then(|(_, name)| version(&name))
    },
    ..Language::NEW
};

pub const KIND: Kind = Kind {
    title: ["Perl", "Perl"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(|around| language::find(around, &PERL)),
    icon: Icon::new("\u{e769}").plain("pl", "pl").needed(),
    tones: Tones::new(Token::Var),
    word: ["con", "with"],
    vars: PERL.vars,
    sample: "5.40",
    ..Kind::NEW
};

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn by_its_path_and_by_its_folder() {
        let dir = Folder::new("perl");
        dir.write("home/app/cpanfile", "");
        dir.program("home/perl5/perlbrew/perls/perl-5.38.0/bin/perl");
        dir.program("usr/bin/perl");
        for folder in ["5.36", "5.40", "vendor_perl", "site_perl"] {
            dir.write(&format!("usr/lib/perl5/{folder}/x"), "");
        }
        let text = |vars: &[&str]| dir.text(Piece::Perl, "home/app", vars);
        let brew = "PATH=@/home/perl5/perlbrew/perls/perl-5.38.0/bin";
        assert_eq!(text(&[brew, "HOME=@/home"]).as_deref(), Some("5.38.0"));
        assert_eq!(
            text(&["PATH=@/usr/bin", "HOME=@/home"]).as_deref(),
            Some("5.40")
        );
        assert_eq!(
            text(&["PERLBREW_PERL=perl-5.36.3"]).as_deref(),
            Some("5.36.3")
        );
    }
}
