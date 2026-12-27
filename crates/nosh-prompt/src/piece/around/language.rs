//! The version of a language that would run here, for whoever manages it:
//! read from what the project asks for, and from where its program is.
//!
//! The program is never run. When only running it would tell, the piece says
//! what the project asks for, or nothing.

use super::super::{Around, Cost, Said, State};
use super::formats::{Tree, entries, plain};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// With Enter held down, the same is not looked at over and over.
pub const COST: Cost = Cost::Slow {
    trust: Duration::from_millis(500),
};

/// How to know the version of a language.
pub struct Language {
    /// As asdf and mise call it.
    pub tools: &'static [&'static str],
    /// The variables of its managers that say a version.
    pub vars: &'static [&'static str],
    /// The files with a version and nothing else.
    pub files: &'static [&'static str],
    /// The files that make a folder, and the ones in it, a project of it.
    pub project: &'static [&'static str],
    /// How the files of such a folder can end.
    pub ends: &'static [&'static str],
    /// What other files of the project ask for.
    pub asks: fn(&Around) -> Option<Asked>,
    /// Its program.
    pub program: &'static str,
    /// The version of a program that is there, when its path does not say it.
    pub own: fn(&Around, &Path) -> Option<String>,
}

impl Language {
    pub const NEW: Self = Self {
        tools: &[],
        vars: &[],
        files: &[],
        project: &[],
        ends: &[],
        asks: |_| None,
        program: "",
        own: |_, _| None,
    };
}

/// The version a project asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// This one: `22`, `3.3.1`, `lts/iron`.
    Exactly(String),
    /// This one or a later one, as `go.mod` says it.
    AtLeast(String),
}

impl Asked {
    fn text(&self) -> &str {
        match self {
            Self::Exactly(text) | Self::AtLeast(text) => text,
        }
    }

    /// Whether a version is good for it. A name says nothing.
    fn takes(&self, real: &str) -> bool {
        let (asked, real) = (numbers(self.text()), numbers(real));
        if asked.is_empty() || real.is_empty() {
            return true;
        }
        match self {
            Self::Exactly(_) => real.iter().zip(&asked).all(|(r, a)| r == a),
            Self::AtLeast(_) => real >= asked,
        }
    }
}

fn numbers(text: &str) -> Vec<u32> {
    let parts = text.split(['.', '-', '+']);
    parts.map_while(|part| part.parse().ok()).collect()
}

/// What the piece of a language says: the version that would run, in the color
/// of what needs a look when the project asks for another one. Without
/// `show = "always"`, only in a project of that language.
pub fn find(around: &Around, language: &Language) -> Option<Said> {
    let said = language.vars.iter().find_map(|name| around.var(name));
    let mut here = said.is_some();
    let mut asked = said.and_then(version).map(Asked::Exactly);
    if asked.is_none()
        && let Some((found, ours)) = in_files(around, language)
    {
        here |= ours;
        asked = Some(found);
    }
    if !here && !around.always() {
        let project = around.nearest(language.project);
        // What is in the home is of the whole home.
        let ours = |file: PathBuf| file.parent() != Some(around.home());
        if !project.is_some_and(ours) && !around.ends(language.ends) {
            return None;
        }
    }
    let asked = asked.or_else(|| (language.asks)(around));
    let real = installed(around, language);
    let (text, state) = match (real, asked) {
        (Some(real), Some(asked)) if !asked.takes(&real) => (real, State::Attention),
        (Some(real), _) => (real, State::Normal),
        (None, Some(asked)) => (asked.text().to_owned(), State::Normal),
        (None, None) => return None,
    };
    let said = Said::new(text.clone()).state(state);
    Some(match text.match_indices('.').nth(1) {
        Some((end, _)) => said.short(&text[..end]),
        None => said,
    })
}

/// What the files of the managers ask for, and whether they are of a project
/// and not of the whole home.
fn in_files(around: &Around, language: &Language) -> Option<(Asked, bool)> {
    let ours = |file: &Path| {
        file.parent()
            .is_some_and(|f| f != around.home() && f != Path::new("/"))
    };
    if let Some(file) = around.nearest(language.files)
        && let Some(text) = around.read(&file)
        && let Some(found) = version(&text)
    {
        return Some((Asked::Exactly(found), ours(&file)));
    }
    let folders = around.cwd().ancestors();
    folders.take(LEVELS).find_map(|folder| {
        MANAGERS.iter().find_map(|name| {
            let file = folder.join(name);
            let text = around.read(&file)?;
            let found = if name.ends_with(".toml") {
                in_mise(&text, language.tools)
            } else {
                in_asdf(&text, language.tools)
            };
            Some((Asked::Exactly(version(&found?)?), ours(&file)))
        })
    })
}

const MANAGERS: &[&str] = &[
    "mise.local.toml",
    "mise.toml",
    ".mise.toml",
    ".config/mise.toml",
    ".config/mise/config.toml",
    ".tool-versions",
];
/// Folders looked at over this one.
const LEVELS: usize = 24;

/// `nodejs 22.3.0 20.1.0`: the first is the one that runs.
fn in_asdf(text: &str, tools: &[&str]) -> Option<String> {
    text.lines().find_map(|line| {
        let mut words = line.split_whitespace();
        let tool = words.next()?;
        let found = words.next()?;
        (tools.contains(&tool) && !found.starts_with('#')).then(|| found.to_owned())
    })
}

/// `node = "22"` in `[tools]`, or `version = "22"` in `[tools.node]`.
fn in_mise(text: &str, tools: &[&str]) -> Option<String> {
    entries(text).find_map(|(section, name, value)| {
        // `core:node`, and the ones with a plugin's name.
        let named = |name: &str| {
            let name = name.trim_matches(['"', '\'']);
            tools.contains(&name.strip_prefix("core:").unwrap_or(name))
        };
        let there = match section.strip_prefix("tools") {
            Some("") => named(name),
            Some(tool) => name == "version" && named(tool.trim_start_matches('.')),
            None => false,
        };
        there.then(|| plain(value))?
    })
}

/// The first line with something, as a version: `22.3.0` out of `v22.3.0`,
/// `node@22`, `ruby-3.3.0` or `temurin-21.0.5+11`; a name as it is.
pub fn version(text: &str) -> Option<String> {
    let mut lines = text.lines().map(str::trim);
    let line = lines.find(|line| !line.is_empty() && !line.starts_with('#'))?;
    let word = line.split([' ', '\t', ',', ':']).next()?;
    if matches!(word, "system" | "ref" | "path" | "latest") {
        return None;
    }
    let starts = |text: &str| text.starts_with(|c: char| c.is_ascii_digit());
    let number = word.split(['-', '@', '=']).find_map(|part| {
        let part = part.strip_prefix('v').unwrap_or(part);
        starts(part).then_some(part)
    });
    let text = match number {
        // `21.0.5+11` is a build of `21.0.5`.
        Some(number) => number.split('+').next()?,
        None => word,
    };
    let good = |c: char| c.is_alphanumeric() || "./-_*".contains(c);
    let text: String = text.chars().take_while(|c| good(*c)).take(24).collect();
    (!text.is_empty()).then_some(text)
}

/// The version of the program that would run.
fn installed(around: &Around, language: &Language) -> Option<String> {
    let file = around.program(language.program)?;
    // The manager decides which one runs each time it is called.
    if file.iter().any(|part| part == "shims") {
        return None;
    }
    let real = std::fs::canonicalize(&file).ok()?;
    match (language.own)(around, &real) {
        // `nightly-2026-12-01` is not the version 2026.
        Some(name) if !name.starts_with(|c: char| c.is_ascii_digit()) => Some(name),
        Some(number) => version(&number),
        None => in_path(&real),
    }
}

/// `22.3.0` in `~/.nvm/versions/node/v22.3.0/bin/node`: the managers have each
/// version in a folder with its name.
fn in_path(file: &Path) -> Option<String> {
    let folders = file.parent()?.ancestors().take(6);
    folders
        .filter_map(|f| f.file_name()?.to_str())
        .find_map(|name| {
            let found = version(name)?;
            let dots = found.matches('.').count();
            let digits = found.starts_with(|c: char| c.is_ascii_digit());
            (digits && dots > 0 && found.split('.').all(|p| !p.is_empty())).then_some(found)
        })
}

/// The value of `#define NAME "8.4.1"` in a header.
pub fn defined(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let mut words = line.trim().strip_prefix("#define")?.split_whitespace();
        (words.next()? == name)
            .then(|| words.next())?
            .map(|value| value.trim_matches('"').to_owned())
    })
}

/// The text of a name in a tree, as [`Asked`] by a range: `>=20 <23`, `^22.1`.
pub fn range(tree: &Tree, path: &[&str]) -> Option<Asked> {
    let text = tree.text(path)?.trim();
    let bare = text.trim_start_matches(['^', '~', '>', '=', ' ']);
    let found = version(bare)?;
    if !found.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    Some(if text.starts_with(['^', '~', '>']) {
        Asked::AtLeast(found)
    } else {
        Asked::Exactly(found)
    })
}

#[cfg(test)]
mod tests {
    use super::super::formats::tests::{Dice, broken};
    use super::*;

    #[test]
    fn versions_as_they_are_written() {
        for (text, found) in [
            ("v22.3.0\n", Some("22.3.0")),
            ("# of the team\n\n 20 \n", Some("20")),
            ("lts/iron", Some("lts/iron")),
            ("ruby-3.3.0@web", Some("3.3.0")),
            ("temurin-21.0.5+11.0.LTS", Some("21.0.5")),
            ("ghc-9.4.8", Some("9.4.8")),
            (
                "stable-x86_64-unknown-linux-gnu",
                Some("stable-x86_64-unknown-li"),
            ),
            ("system", None),
            ("ref:v1", None),
            ("$(id)", None),
            ("", None),
        ] {
            assert_eq!(version(text).as_deref(), found, "{text}");
        }
    }

    #[test]
    fn what_is_asked_and_what_there_is() {
        let exactly = |text: &str| Asked::Exactly(text.to_owned());
        let least = |text: &str| Asked::AtLeast(text.to_owned());
        for (asked, real, yes) in [
            (exactly("22"), "22.3.0", true),
            (exactly("22.4"), "22.3.0", false),
            (exactly("lts/iron"), "20.1.0", true),
            (least("1.21"), "1.23.4", true),
            (least("1.24"), "1.23.4", false),
            (exactly("3.*"), "3.2", true),
        ] {
            assert_eq!(asked.takes(real), yes, "{asked:?} {real}");
        }
    }

    #[test]
    fn the_files_of_the_managers() {
        let asdf = "nodejs 22.3.0 20\npython 3.12 # x\nruby\n";
        assert_eq!(in_asdf(asdf, &["nodejs"]).as_deref(), Some("22.3.0"));
        assert_eq!(in_asdf(asdf, &["ruby"]), None);
        let mise = "[env]\nnode = \"1\"\n[tools]\nnode = \"22\"\n\"core:go\" = [\"1.23\"]\n[tools.ruby]\nversion = \"3.3\"\n";
        for (tool, found) in [("node", "22"), ("go", "1.23"), ("ruby", "3.3")] {
            assert_eq!(in_mise(mise, &[tool]).as_deref(), Some(found));
        }
        let mut dice = Dice(7);
        for _ in 0..4000 {
            let (asdf, mise) = (broken(asdf, &mut dice), broken(mise, &mut dice));
            let _ = (in_asdf(&asdf, &["ruby"]), in_mise(&mise, &["ruby"]));
            let _ = (version(&asdf), defined(&mise, "x"));
        }
    }
}
