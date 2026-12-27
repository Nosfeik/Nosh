//! Rust: the toolchain of the project or of `rustup default`, and its version
//! when it is known without asking it: a toolchain by number says it, and
//! `stable` in the manual that comes with it.

use super::around::formats::value;
use super::around::language::{self, Asked, COST, Language, version};
use super::{Around, Does, Group, Icon, Kind, Tones};
use nosh_config::Token;
use std::path::{Path, PathBuf};

const RUST: Language = Language {
    tools: &["rust"],
    project: &["Cargo.toml", "rust-project.json"],
    ends: &["rs"],
    asks: |around| match toolchain(around)? {
        (name, true) => Some(Asked::Exactly(name)),
        (_, false) => None,
    },
    program: "rustc",
    own,
    ..Language::NEW
};

const FILES: &[&str] = &["rust-toolchain.toml", "rust-toolchain"];

/// The name of the one in force, `stable` or `1.83.0`, and whether somebody
/// has asked for it here.
fn toolchain(around: &Around) -> Option<(String, bool)> {
    if let Some(name) = around.var("RUSTUP_TOOLCHAIN") {
        return Some((short(name)?, true));
    }
    if let Some(file) = around.nearest(FILES) {
        let text = around.read(&file)?;
        let name = value(&text, "toolchain", "channel");
        // The old one has only the name.
        let name = name.or_else(|| text.lines().next().map(str::to_owned));
        return Some((short(&name?)?, true));
    }
    let settings = around.read(&home(around).join("settings.toml"))?;
    Some((short(&value(&settings, "", "default_toolchain")?)?, false))
}

fn home(around: &Around) -> PathBuf {
    match around.var("RUSTUP_HOME") {
        Some(folder) => PathBuf::from(folder),
        None => around.home().join(".rustup"),
    }
}

/// `nightly-2026-12-01` out of `nightly-2026-12-01-x86_64-unknown-linux-gnu`.
fn short(name: &str) -> Option<String> {
    const MACHINES: &[&str] = &["-x86_64", "-aarch64", "-i686", "-arm", "-riscv", "-powerpc"];
    let name = name.trim();
    let end = MACHINES.iter().filter_map(|m| name.find(m)).min();
    let name: String = name[..end.unwrap_or(name.len())].chars().take(24).collect();
    let good = |c: char| c.is_ascii_alphanumeric() || "-._".contains(c);
    (!name.is_empty() && name.chars().all(good)).then_some(name)
}

/// `rustc` is a link to rustup, which chooses, or it is of the system.
fn own(around: &Around, file: &Path) -> Option<String> {
    if file.file_name()? == "rustc" && !file.starts_with(home(around)) {
        return manual(around, file.ancestors().nth(2)?);
    }
    let (name, _) = toolchain(around)?;
    if name.starts_with(|c: char| c.is_ascii_digit()) {
        return Some(name);
    }
    let folders = std::fs::read_dir(home(around).join("toolchains"));
    let folders = folders.into_iter().flatten().take(64).flatten();
    let mut folders = folders.map(|folder| folder.path());
    let folder = folders.find(|folder| {
        let whole = folder.file_name().and_then(|n| n.to_str());
        whole.and_then(short).as_ref() == Some(&name)
    });
    let found = folder.and_then(|folder| manual(around, &folder));
    Some(match found {
        // The version of stable; of a nightly, that it is one matters more.
        Some(number) if name == "stable" => number,
        _ => name,
    })
}

/// `.TH RUSTC "1" "November 2026" "rustc 1.83.0 (90b35a623 2024-11-26)" ...`.
fn manual(around: &Around, folder: &Path) -> Option<String> {
    let text = around.read(&folder.join("share/man/man1/rustc.1"))?;
    let title = text.lines().find(|line| line.starts_with(".TH"))?;
    version(title.split("\"rustc ").nth(1)?.trim_end_matches('"'))
}

pub const KIND: Kind = Kind {
    title: ["Rust", "Rust"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(|around| language::find(around, &RUST)),
    icon: Icon::new("\u{e7a8}").plain("rs", "rs").needed(),
    tones: Tones::new(Token::Var),
    word: ["con", "with"],
    vars: &["RUSTUP_TOOLCHAIN", "RUSTUP_HOME"],
    sample: "1.83.0",
    ..Kind::NEW
};

#[cfg(test)]
mod tests {
    use super::super::around::tests::Folder;
    use nosh_config::section::Piece;

    #[test]
    fn the_toolchain_in_force() {
        let dir = Folder::new("rust");
        dir.write("app/Cargo.toml", "[package]\n");
        dir.write("app/src/x", "");
        dir.program(".cargo/bin/rustup");
        dir.link(".cargo/bin/rustc", "rustup");
        let machine = "x86_64-unknown-linux-gnu";
        let settings = format!("version = \"12\"\ndefault_toolchain = \"stable-{machine}\"\n");
        dir.write(".rustup/settings.toml", settings);
        let text = |vars: &[&str]| {
            let mut all = vec!["PATH=@/.cargo/bin"];
            all.extend(vars);
            dir.text(Piece::Rust, "app/src", &all)
        };
        // Its number is only known by running it: its name, then.
        assert_eq!(text(&[]).as_deref(), Some("stable"));
        dir.write(
            &format!(".rustup/toolchains/stable-{machine}/share/man/man1/rustc.1"),
            ".TH RUSTC \"1\" \"November 2024\" \"rustc 1.83.0 (90b35a623 2024-11-26)\" \"User Commands\"\n",
        );
        assert_eq!(text(&[]).as_deref(), Some("1.83.0"));
        dir.write(
            "app/rust-toolchain.toml",
            "[toolchain]\nchannel = \"nightly-2026-12-01\"\n",
        );
        assert_eq!(text(&[]).as_deref(), Some("nightly-2026-12-01"));
        dir.write(
            "app/rust-toolchain.toml",
            "[toolchain]\nchannel = \"1.80\"\n",
        );
        assert_eq!(text(&[]).as_deref(), Some("1.80"));
        assert_eq!(text(&["RUSTUP_TOOLCHAIN=beta"]).as_deref(), Some("beta"));
        assert_eq!(
            dir.text(Piece::Rust, ".rustup", &["PATH=@/.cargo/bin"]),
            None
        );
    }
}
