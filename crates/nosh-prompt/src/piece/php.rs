//! PHP, of phpenv, asdf or the system: Debian has it in the name of its
//! program (`php8.2`), and whoever has its headers, there.

use super::around::formats::json;
use super::around::language::{self, COST, Language, defined, range};
use super::{Does, Group, Icon, Kind, Tones};
use nosh_config::Token;

const PHP: Language = Language {
    tools: &["php"],
    vars: &["PHPENV_VERSION", "ASDF_PHP_VERSION", "MISE_PHP_VERSION"],
    files: &[".php-version"],
    project: &["composer.json", "artisan", "wp-config.php"],
    ends: &["php"],
    asks: |around| {
        let composer = json(&around.read(&around.nearest(&["composer.json"])?)?);
        range(&composer, &["config", "platform", "php"])
            .or_else(|| range(&composer, &["require", "php"]))
    },
    program: "php",
    own: |around, file| {
        let name = file.file_name()?.to_str()?;
        let header = file.ancestors().nth(2)?;
        let header = around.read(&header.join("include/php/main/php_version.h"));
        let found = header.and_then(|text| defined(&text, "PHP_VERSION"));
        found.or_else(|| Some(name.strip_prefix("php")?.to_owned()).filter(|v| !v.is_empty()))
    },
};

pub const KIND: Kind = Kind {
    title: ["PHP", "PHP"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(|around| language::find(around, &PHP)),
    icon: Icon::new("\u{e73d}").plain("php", "php").needed(),
    tones: Tones::new(Token::Var),
    word: ["con", "with"],
    vars: PHP.vars,
    sample: "8.3.14",
    ..Kind::NEW
};

#[cfg(test)]
mod tests {
    use super::super::State;
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn by_its_name_and_by_its_headers() {
        let dir = Folder::new("php");
        dir.write("app/index.php", "");
        dir.program("bin/php8.2");
        dir.link("bin/php", "php8.2");
        let says = || dir.says(Piece::Php, "app", &["PATH=@/bin"], &[]).unwrap();
        assert_eq!(says().text, "8.2");
        dir.write(
            "include/php/main/php_version.h",
            "#define PHP_VERSION \"8.2.26\"\n",
        );
        assert_eq!(says().text, "8.2.26");
        dir.write("app/composer.json", r#"{"require": {"php": "^8.3"}}"#);
        assert_eq!(says().state, State::Attention);
        assert_eq!(dir.text(Piece::Php, "app", &[]).as_deref(), Some("8.3"));
        assert_eq!(dir.text(Piece::Php, "bin", &["PATH=@/bin"]), None);
    }
}
