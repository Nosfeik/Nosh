//! What the preview shows, from the design: a situation for each thing that
//! can change in the prompt, and a line for each color.

use crate::world::TARGET;
use nosh_prompt::facts::Tunnel;
use nosh_prompt::{Facts, scenes};

/// The situations of the prompt's own sheet that go in the preview, with
/// what is being written in each.
const SHAPE: &[(&str, &str)] = &[
    ("Nada puesto", "nosh eng new olmeca"),
    ("VPN arriba", "target set 10.10.11.42"),
    ("Con target", "nmap -sV $TARGET"),
    ("Tardó", ""),
    ("Falló", ""),
    ("En Exegol", ""),
    ("Root", "nvim hosts"),
    ("En un repo", "cargo test"),
    ("Por SSH en la víctima", "id"),
];

/// The first of them in a small window: from "Con target" on.
pub const SMALL: usize = 2;

pub fn shape() -> Vec<(Facts, &'static str)> {
    let all = scenes::scenes();
    SHAPE
        .iter()
        .filter_map(|(name, command)| {
            let scene = all.iter().find(|s| s.name == *name)?;
            Some((scene.facts.clone(), *command))
        })
        .collect()
}

pub fn named(name: &str) -> Facts {
    let mut all = scenes::scenes().into_iter();
    all.find(|s| s.name == name)
        .map_or_else(Facts::default, |s| s.facts)
}

/// The least that tells a layout from the others.
pub fn sample() -> Facts {
    Facts {
        tunnel: Tunnel::None,
        target: Some(TARGET.to_owned()),
        ..named("VPN arriba")
    }
}

/// Everything at once: what the pieces can say.
pub fn full() -> Facts {
    let mut repo = named("En un repo").git;
    if let Some(git) = &mut repo {
        git.head = nosh_prompt::facts::Head::Branch("main".to_owned());
    }
    Facts {
        git: repo,
        took: Some(252),
        failed: Some(1),
        ..named("En Exegol")
    }
}

pub const PAST: (&str, &str) = ("ip -br a show tun0", "tun0  UNKNOWN  10.10.14.7/23");

pub const COLORS: &[&str] = &[
    "sudo nmap -sC -sV -p 80,443,8443 10.10.11.0/24 --exclude $GATEWAY -oA web",
    concat!(
        "ffuf -u https://portal.olmeca.htb:8443/api/v2/FUZZ?id=3 -w /usr/share/seclists/Discovery/Web-Content/raft-small-words.txt -H \"Authorization: Bearer ",
        "eyJhbGciOiJIUzI1NiJ9\" -fc 404 | tee api.txt"
    ),
    "impacket-secretsdump olmeca.htb/fsmith:'Otono#2026'@10.10.11.42 -just-dc-ntlm > ntds.txt; ll loot/",
    "hashcat -m 13100 '$krb5tgs$23$*svc_web$OLMECA.HTB$http/portal*$63386d22d359' /usr/share/wordlists/rockyou.txt -r best64.rule",
    "gobster dir -u http://10.10.12.42/ -w /usr/share/wordlist/common.txt --treads 50 -o \"salida.txt",
];

/// The one of them with the most to see in little room.
pub const BEST: usize = 2;

pub const ONE: &str = "nxc smb 10.10.11.42 -u svc_web";
