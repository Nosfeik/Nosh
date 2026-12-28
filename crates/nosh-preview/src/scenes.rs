//! What the preview shows, from the design: a situation for each thing that
//! can change in the prompt, and a line for each color.

use crate::world::TARGET;
use nosh_config::Config;
use nosh_config::section::Piece;
use nosh_core::Shared;
use nosh_prompt::facts::{Changes, Tunnel};
use nosh_prompt::piece::{Around, Cost, Does, Group, Here, kind};
use nosh_prompt::{Facts, scenes};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The situations of the prompt's own sheet that go in the preview, with
/// what is being written in each: the first ones say more.
const SHAPE: &[(&str, &str)] = &[
    ("Con target", "nmap -sV $TARGET"),
    ("En un repo", "cargo test"),
    ("Falló", ""),
    ("En Exegol", ""),
    ("Por SSH en la víctima", "id"),
    ("Nada puesto", "nosh eng new olmeca"),
    ("VPN arriba", "target set 10.10.11.42"),
    ("Tardó", ""),
    ("Root", "nvim hosts"),
];

pub fn shape() -> Vec<(Facts, &'static str)> {
    let all = scenes::scenes();
    SHAPE
        .iter()
        .filter_map(|(name, command)| {
            let scene = all.iter().find(|s| s.name == *name)?;
            let mut facts = scene.facts.clone();
            if *name == "En un repo" {
                // Where the languages and the rest have something to say.
                facts.said = nosh_prompt::piece::samples();
                facts.git = full().git;
            }
            Some((facts, *command))
        })
        .collect()
}

/// A command that ran, and where.
pub struct Ran {
    pub facts: Facts,
    /// It is the first one in its folder.
    pub moved: bool,
    pub command: &'static str,
    pub output: Option<&'static str>,
    pub time: &'static str,
}

pub fn history() -> Vec<Ran> {
    let ran = |name, moved, command, output, time| Ran {
        facts: named(name),
        moved,
        command,
        output,
        time,
    };
    vec![
        ran(
            "Con target",
            true,
            "ls",
            Some("full.nmap  web.nmap"),
            "14:28",
        ),
        ran("Con target", false, "nmap -sV $TARGET", None, "14:30"),
    ]
}

/// The facts, and with them what each piece that is wanted and comes by itself
/// has found out. The options of the ones that only say the time or how long
/// something took are followed.
pub fn dressed(facts: &Facts, config: &Config) -> Facts {
    let mut facts = facts.clone();
    let here = Arc::new(Here {
        cwd: "/".into(),
        home: "/".into(),
        path: Vec::new(),
        ran: Some(TOOK),
        slow: config.prompt.slow.min(1),
        shared: Arc::new(Shared::new(None)),
        files: Arc::default(),
    });
    let alone = Arc::new(Here {
        cwd: "/".into(),
        home: "/".into(),
        path: Vec::new(),
        ran: None,
        slow: here.slow,
        shared: here.shared.clone(),
        files: here.files.clone(),
    });
    for piece in config.prompt.wanted() {
        let what = kind(piece);
        if let Some(said) = nosh_prompt::piece::told(&config.prompt, piece) {
            facts.said.insert(piece, said);
        }
        let Does::Find(find) = what.does else {
            continue;
        };
        let free = what.cost == Cost::Free && what.vars.is_empty();
        if !free || !matches!(what.group, Group::Shell | Group::System) {
            continue;
        }
        let ask = |here: &Arc<Here>| {
            let own = config.prompt.of(piece);
            find(&Around::new(here, what, &BTreeMap::new(), own, false))
        };
        let said = ask(&here);
        // Anything else would be about this machine; the hour is of all of them.
        let hour = piece == Piece::Time || said.as_ref().is_some_and(|s| s.clock.is_some());
        let made_up = hour || said != ask(&alone);
        if let Some(said) = said.filter(|_| made_up) {
            facts.said.insert(piece, said);
        }
    }
    facts
}

/// The thousandths of a second the last command took.
const TOOK: u64 = 252_000;

pub fn named(name: &str) -> Facts {
    let mut all = scenes::scenes().into_iter();
    all.find(|s| s.name == name)
        .map_or_else(Facts::default, |s| s.facts)
}

/// The least that tells a layout from the others, short enough for a small
/// terminal: something at each side.
pub fn sample() -> Facts {
    let mut facts = Facts {
        tunnel: Tunnel::None,
        target: Some(TARGET.to_owned()),
        ..named("VPN arriba")
    };
    if let Some(last) = facts.folder.parts.last_mut() {
        "htb".clone_into(&mut last.name);
    }
    facts
}

/// The same with two pieces together, for what goes between them, and still
/// short: with less room one of them would go.
pub fn together() -> Facts {
    let mut facts = Facts {
        git: full().git,
        target: Some("dc01".to_owned()),
        ..sample()
    };
    if let Some(git) = &mut facts.git {
        git.changes = Changes::default();
    }
    facts
}

/// In the middle of the work: a tunnel, a target, a repository and a command
/// that took a while.
pub fn busy() -> Facts {
    Facts {
        container: None,
        failed: None,
        folder: sample().folder,
        ..full()
    }
}

/// In a folder that each way of writing one leaves different.
pub fn cuttable(mut facts: Facts) -> Facts {
    let names = ["~", "htb", "web", "src"];
    let part = |(at, name): (usize, &&str)| {
        let inner = at > 0 && at + 1 < names.len();
        nosh_prompt::facts::Part {
            name: (*name).to_owned(),
            short: inner.then(|| name.chars().take(1).collect()),
            anchor: !inner,
        }
    };
    facts.folder.parts = names.iter().enumerate().map(part).collect();
    facts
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
        said: nosh_prompt::piece::samples(),
        ..named("En Exegol")
    }
}

/// First the ones that have it all: theirs, mine and what is wrong.
pub const COLORS: &[&str] = &[
    "impacket-secretsdump olmeca.htb/fsmith:'Otono#2026'@10.10.11.42 -just-dc-ntlm > ntds.txt; ll loot/",
    "gobster dir -u http://10.10.12.42/ -w /usr/share/wordlist/common.txt --treads 50 -o \"salida.txt",
    "sudo nmap -sC -sV -p 80,443,8443 10.10.11.0/24 --exclude $GATEWAY -oA web",
    concat!(
        "ffuf -u https://portal.olmeca.htb:8443/api/v2/FUZZ?id=3 -w /usr/share/seclists/Discovery/Web-Content/raft-small-words.txt -H \"Authorization: Bearer ",
        "eyJhbGciOiJIUzI1NiJ9\" -fc 404 | tee api.txt"
    ),
    "hashcat -m 13100 '$krb5tgs$23$*svc_web$OLMECA.HTB$http/portal*$63386d22d359' /usr/share/wordlists/rockyou.txt -r best64.rule",
];

pub const ONE: &str = "nxc smb 10.10.11.42 -u svc_web";
