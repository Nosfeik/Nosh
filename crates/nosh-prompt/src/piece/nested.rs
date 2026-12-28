//! The program this shell was opened from: a file manager, an editor, a
//! `nix-shell`. Each one says it with a variable; they are in a list, one line
//! each.

use super::{Around, Cost, Does, Group, Icon, Kind, Said, Tones};
use nosh_config::Token;
use std::path::Path;

pub const KIND: Kind = Kind {
    title: ["Dentro de", "Inside"],
    group: Group::Shell,
    cost: Cost::File,
    does: Does::Find(find),
    icon: Icon::new("\u{f2d2}")
        .plain("⧉", "")
        .called(["en", "in"])
        .needed(),
    tones: Tones::new(Token::Option),
    turn: 35,
    row: Some(35),
    word: ["en", "in"],
    vars: &[
        "RANGER_LEVEL",
        "YAZI_LEVEL",
        "NNNLVL",
        "LF_LEVEL",
        "XPLR_PID",
        "MC_SID",
        "NVIM",
        "VIM_TERMINAL",
        "VIMRUNTIME",
        "IN_NIX_SHELL",
        "CHEZMOI_SUBSHELL",
        "TOOLBOX_PATH",
        "DISTROBOX_ENTER_PATH",
        "CONTAINER_ID",
    ],
    sample: "yazi",
    ..Kind::NEW
};

/// What a program leaves in the shells it opens.
enum Says {
    /// How many of them there are, one inside the other.
    Level,
    /// Only that it is there.
    Itself,
}

const PROGRAMS: &[(&str, &str, Says)] = &[
    ("RANGER_LEVEL", "ranger", Says::Level),
    ("YAZI_LEVEL", "yazi", Says::Level),
    ("NNNLVL", "nnn", Says::Level),
    ("LF_LEVEL", "lf", Says::Level),
    ("XPLR_PID", "xplr", Says::Itself),
    ("MC_SID", "mc", Says::Itself),
    ("CHEZMOI_SUBSHELL", "chezmoi", Says::Itself),
];

fn find(around: &Around) -> Option<Said> {
    let mut all: Vec<String> = Vec::new();
    all.extend(container(around));
    all.extend(nix(around).map(str::to_owned));
    all.extend(editor(around).map(str::to_owned));
    for (var, name, says) in PROGRAMS {
        let Some(value) = around.var(var) else {
            continue;
        };
        let level = match says {
            Says::Level => value.parse::<u32>().unwrap_or(1),
            Says::Itself => 1,
        };
        all.push(match level {
            0 => continue,
            1 => (*name).to_owned(),
            level => format!("{name} {level}"),
        });
    }
    let first = all.first()?.clone();
    let said = Said::new(all.join(" "));
    Some(if all.len() > 1 {
        said.short(first)
    } else {
        said
    })
}

/// Both editors leave where their files are; only Neovim has it in its name.
fn editor(around: &Around) -> Option<&'static str> {
    let files = around.var("VIMRUNTIME");
    if around.var("NVIM").is_some() || files.is_some_and(|f| f.contains("nvim")) {
        return Some("nvim");
    }
    (files.is_some() || around.var("VIM_TERMINAL").is_some()).then_some("vim")
}

fn nix(around: &Around) -> Option<&'static str> {
    around.var("IN_NIX_SHELL").map(|kind| match kind {
        "pure" => "nix-shell pure",
        _ => "nix-shell",
    })
}

/// The containers one works in as at home. The others are the machine's.
fn container(around: &Around) -> Option<String> {
    if around.var("DISTROBOX_ENTER_PATH").is_some() {
        return Some(around.var("CONTAINER_ID").unwrap_or("distrobox").to_owned());
    }
    around.var("TOOLBOX_PATH")?;
    let text = around.read(Path::new("/run/.containerenv"));
    Some(name(&text.unwrap_or_default()).unwrap_or_else(|| "toolbox".to_owned()))
}

/// `name="fedora-toolbox-43"`.
fn name(text: &str) -> Option<String> {
    let name = text.lines().find_map(|line| line.strip_prefix("name="))?;
    let name = name.trim_matches('"');
    (!name.is_empty()).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::piece::around::tests::says;
    use nosh_config::section::Piece;

    #[test]
    fn each_one_by_what_it_leaves() {
        for (vars, text) in [
            (&[][..], None),
            (&["RANGER_LEVEL=1"], Some("ranger")),
            (&["YAZI_LEVEL=2"], Some("yazi 2")),
            (&["NNNLVL=1"], Some("nnn")),
            (&["LF_LEVEL=1"], Some("lf")),
            (&["XPLR_PID=4242"], Some("xplr")),
            (&["MC_SID=4242"], Some("mc")),
            (&["CHEZMOI_SUBSHELL=1"], Some("chezmoi")),
            (&["VIMRUNTIME=/usr/share/vim/vim91"], Some("vim")),
            (&["VIM_TERMINAL=901"], Some("vim")),
            (&["VIMRUNTIME=/usr/share/nvim/runtime"], Some("nvim")),
            (&["NVIM=/run/user/1000/nvim.1.0"], Some("nvim")),
            (&["IN_NIX_SHELL=impure"], Some("nix-shell")),
            (&["IN_NIX_SHELL=pure"], Some("nix-shell pure")),
            (
                &[
                    "DISTROBOX_ENTER_PATH=/usr/bin/distrobox-enter",
                    "CONTAINER_ID=kali",
                ],
                Some("kali"),
            ),
            // Other things use this name.
            (&["CONTAINER_ID=kali"], None),
            (&["YAZI_LEVEL=1", "NVIM=/x"], Some("nvim yazi")),
        ] {
            let said = says(Piece::Nested, Path::new("/"), vars, &[]);
            assert_eq!(said.map(|s| s.text).as_deref(), text, "{vars:?}");
        }
        let text = "engine=\"podman-5.6.2\"\nname=\"fedora-toolbox-43\"\nid=\"12\"\n";
        assert_eq!(name(text).as_deref(), Some("fedora-toolbox-43"));
        assert_eq!(name(""), None);
    }
}
