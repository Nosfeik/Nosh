//! Lines of a pentester with their colors, dark and light.

use nosh_lab::{Home, Look, Picture, Scene, Shell};
use std::io;
use std::path::Path;

/// Name of the file, and the line. The files they name are made in the
/// temporary home, and the tools too, when the machine does not have them:
/// nothing runs, only the color of the name depends on it.
const LINES: &[(&str, &str)] = &[
    (
        "1-nmap",
        "sudo nmap -sC -sV -p 22,80,443,8000-8100 --min-rate 5000 10.10.10.0/24 -oA scan/red",
    ),
    (
        "2-ffuf",
        "ffuf -u https://api.target.htb:8443/v1/FUZZ?debug=1 -w ~/SecLists/common.txt -mc 200,301 -o ffuf.json",
    ),
    (
        "3-hash",
        "hashcat -m 13100 '$krb5tgs$23$*svc_web$CORP.LOCAL$http/portal*$63386d22d359fe42' ~/SecLists/rockyou.txt -r ~/reglas/best64.rule",
    ),
    (
        "4-nxc",
        "export LHOST=127.0.0.1; nxc smb 10.10.10.10 dc01.corp.local -u administrador -p 'Verano2026!' --shares >> hosts.txt",
    ),
    (
        "5-curl",
        concat!(
            "curl -s -X POST \"http://$TARGET:8080/login?next=/admin\" -H 'Authorization: Bearer ",
            "eyJhbGciOi.eyJzdWIi.c2ln' -H 'X-Forwarded-For: 127.0.0.1' -d '{\"user\":\"admin\"}'"
        ),
    ),
    (
        "6-error",
        "cat hosts.txt | gerp -v 10.10.10.1 | xargs -n1 -P8 nmap -p 99999 -iL ~/no/existe.txt > hosts.txt",
    ),
    (
        "7-secretsdump",
        "proxychains4 -q impacket-secretsdump 'corp.local/svc_backup:Backup#2024@10.10.10.5' -just-dc-ntlm",
    ),
    (
        "8-shell",
        "for i in {1..254}; do ping -c1 -W1 10.10.14.$i | grep 'bytes from' & done; echo $(date +%F)",
    ),
];

const TOOLS: &[&str] = &[
    "nmap",
    "ffuf",
    "hashcat",
    "nxc",
    "curl",
    "proxychains4",
    "impacket-secretsdump",
    "sudo",
    "ping",
];

pub fn take(folder: &str) -> io::Result<()> {
    let folder = Path::new(folder);
    let picture = Picture::new(34.0)?;
    let themes = [
        ("oscuro", "dark", Look::DARK),
        ("claro", "light", Look::LIGHT),
    ];
    for (name, theme, look) in themes {
        let mut screens = Vec::new();
        for (file, line) in LINES {
            let screen = shot(theme, line)?;
            let scene = Scene {
                screen: &screen,
                look,
            };
            picture.save(&[scene], &folder.join(format!("{file}-{name}.png")))?;
            screens.push(screen);
        }
        let scenes: Vec<Scene<'_>> = screens
            .iter()
            .map(|screen| Scene { screen, look })
            .collect();
        picture.save(&scenes, &folder.join(format!("todas-{name}.png")))?;
    }
    Ok(())
}

fn shot(theme: &str, line: &str) -> io::Result<vt100::Screen> {
    let mut home = Home::plain()?;
    let prompt = if theme == "dark" {
        "#60a5fa"
    } else {
        "#2563cf"
    };
    home.write(
        ".zshrc",
        &format!("PS1='%F{{{prompt}}}❯%f '\nTARGET=10.10.10.5\nsource $NOSH_LAB_PLUGIN\n"),
    )?;
    for file in [
        "hosts.txt",
        "SecLists/common.txt",
        "SecLists/rockyou.txt",
        "reglas/best64.rule",
        "scan/x",
    ] {
        home.write(file, "")?;
    }
    for tool in TOOLS {
        home.tool(tool, "")?;
    }
    home.set("NOSH_THEME", theme);
    let mut shell = Shell::sized(&home, 12, 62)?;
    shell.type_text(line);
    shell.settle();
    Ok(shell.screen().clone())
}
