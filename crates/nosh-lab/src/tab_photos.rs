//! Tab and templates, as pictures: `nosh-lab tab-photos FOLDER`.

use nosh_lab::{Home, Look, Picture, Scene, Shell};
use std::io;
use std::path::Path;

/// Name of the file, and what is typed, a group of keys at a time. There is a
/// screen for each `None`.
type Take = (&'static str, u16, &'static [Option<&'static str>]);

const TAKES: &[Take] = &[
    ("1-flags", 24, &[Some("gobuster dir -\t"), None]),
    (
        "2-valores",
        12,
        &[
            Some("ffuf -u http://$TARGET/FUZZ -w \t"),
            None,
            Some("\x03"),
            Some("ffuf -u http://$TARGET/FUZZ -mc 200,30\t"),
            None,
            Some("\x03"),
            Some("curl -s http://$TARGET/ -H \"X-\t"),
            None,
        ],
    ),
    (
        "3-tabla",
        24,
        &[Some("hashcat -m kerbe\t"), None, Some("\t\x1b[B"), None],
    ),
    (
        "4-plantilla",
        8,
        &[
            Some("gobuster\x18\x14"),
            Some("\x1b[B"),
            None,
            Some("\x07\x15"),
            Some("hashcat hibrido\x18\x14"),
            None,
            Some("ntlm\t"),
            None,
            Some("\t"),
            Some("\r"),
            Some("\t"),
            None,
            Some("has\t"),
            Some("\t"),
            None,
            Some("\t"),
            None,
        ],
    ),
];

pub fn take(folder: &str) -> io::Result<()> {
    let folder = Path::new(folder);
    let picture = Picture::new(30.0)?;
    for (theme, name, look) in [
        ("dark", "oscuro", Look::DARK),
        ("light", "claro", Look::LIGHT),
    ] {
        for (file, rows, keys) in TAKES {
            let screens = screens(theme, *rows, keys)?;
            let scenes: Vec<Scene<'_>> = screens
                .iter()
                .map(|screen| Scene { screen, look })
                .collect();
            picture.save(&scenes, &folder.join(format!("{file}-{name}.png")))?;
        }
    }
    Ok(())
}

fn screens(theme: &str, rows: u16, keys: &[Option<&str>]) -> io::Result<Vec<vt100::Screen>> {
    let mut home = Home::plain()?;
    let prompt = if theme == "dark" {
        "#60a5fa"
    } else {
        "#2563cf"
    };
    home.write(
        ".zshrc",
        &format!(
            "PS1='%F{{{prompt}}}❯%f '\nNOSH_LANG=es TARGET=10.10.10.5\n\
             autoload -U compinit && compinit -u\nsource $NOSH_LAB_PLUGIN\n"
        ),
    )?;
    for (list, size) in [
        ("raft-medium-directories", 250_132),
        ("raft-small-directories", 163_201),
        ("DirBuster-2007_directory-list-2.3-medium", 1_802_669),
        ("common", 38_467),
        ("big", 183_252),
    ] {
        let path = format!("SecLists/Discovery/Web-Content/{list}.txt");
        home.write(&path, &"x".repeat(size))?;
    }
    home.write("hashes.txt", "x")?;
    // compinit moves its dump to its place with it.
    home.real(&["mv"])?;
    for tool in ["gobuster", "ffuf", "hashcat", "curl"] {
        home.tool(tool, "")?;
    }
    home.set("NOSH_THEME", theme);
    let mut shell = Shell::sized(&home, rows, 104)?;
    let mut screens = Vec::new();
    for keys in keys {
        match keys {
            Some("\x03") => {
                shell.send(b"\x03");
                shell.settle();
                shell.send(b"\x0c");
                shell.settle();
            }
            Some(keys) => shell.type_text(keys),
            None => screens.push(shell.screen().clone()),
        }
    }
    Ok(screens)
}
