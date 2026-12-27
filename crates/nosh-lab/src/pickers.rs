//! Pictures of the pickers: a home with the lists and the files of an
//! engagement, all made up, and the keys pressed in a real zsh.

use nosh_lab::{Home, Look, Picture, Scene, Shell, keys};
use std::io;
use std::path::Path;
use std::time::Duration;

const ROWS: u16 = 26;
const COLUMNS: u16 = 118;

/// Name of the picture, what is typed, the key, and what is typed in the
/// picker. `|` in the last one is another key: `^N`, `^I`.
const SCENES: &[(&str, &str, &str, &[&str])] = &[
    (
        "1-wordlists",
        "ffuf -u https://olmeca.htb/FUZZ -w ",
        "\\ei",
        &["raft med"],
    ),
    ("2-wordlists-grupos", "", "\\ei", &["^N", "^N"]),
    ("3-locate", "bat ", "^T", &["nmap olm"]),
    ("4-historial", "", "^R", &["10.10 smb", "^N"]),
    ("5-carpetas", "", "\\ec", &[]),
    ("6-targets", "nxc smb ", "\\eo", &[]),
    ("7-plantillas", "", "\\ee", &["nmap udp"]),
    ("8-varios", "cat ", "^T", &["scans", "^I", "^I"]),
    ("9-nada", "", "^T", &["zzqx"]),
];

pub fn take(folder: &str) -> io::Result<()> {
    let folder = Path::new(folder);
    let picture = Picture::new(26.0)?;
    for (name, theme, look) in [
        ("oscuro", "dark", Look::DARK),
        ("claro", "light", Look::LIGHT),
    ] {
        let home = engagement(theme)?;
        for (file, line, key, typed) in SCENES {
            let mut shell = open(&home, line, key)?;
            for text in *typed {
                shell.send(&keys(text));
                shell.quiet(Duration::from_millis(80));
            }
            let screen = shell.screen().clone();
            let scene = Scene {
                screen: &screen,
                look,
            };
            picture.save(&[scene], &folder.join(format!("{file}-{name}.png")))?;
        }
        // One letter after another.
        let mut shell = open(&home, "ffuf -u https://olmeca.htb/FUZZ -w ", "\\ei")?;
        let mut frames = vec![shell.screen().clone()];
        for (at, key) in "raft dir".chars().enumerate() {
            shell.send(key.to_string().as_bytes());
            shell.quiet(Duration::from_millis(60));
            if [0, 3, 7].contains(&at) {
                frames.push(shell.screen().clone());
            }
        }
        shell.send(b"\r");
        shell.quiet(Duration::from_millis(150));
        frames.push(shell.screen().clone());
        let scenes: Vec<Scene<'_>> = frames.iter().map(|screen| Scene { screen, look }).collect();
        picture.save(&scenes, &folder.join(format!("tira-{name}.png")))?;
    }
    // In a narrow window what it has inside goes under the list.
    let home = engagement("dark")?;
    let mut narrow = Shell::sized(&home, 30, 76)?;
    home.nosh(&["locate", "--refresh"])?;
    narrow.type_text("bat ");
    narrow.send(&keys("^T"));
    narrow.quiet(Duration::from_millis(250));
    narrow.type_text("nmap");
    let screen = narrow.screen().clone();
    let scene = Scene {
        screen: &screen,
        look: Look::DARK,
    };
    picture.save(&[scene], &folder.join("3-locate-angosta.png"))?;
    home.append(".zshrc", "NOSH_ACCENT=blue\nPS1=${PS1//f75e7d/60a5fa}\n")?;
    let look = Look {
        cursor: 0x60a5fa,
        ..Look::DARK
    };
    for (file, line, key, typed) in [
        (
            "1-wordlists",
            "ffuf -u https://olmeca.htb/FUZZ -w ",
            "\\ei",
            "raft",
        ),
        ("3-locate", "cat ", "^T", "nmap olm"),
        ("4-historial", "", "^R", "10.10 smb"),
    ] {
        let mut shell = open(&home, line, key)?;
        shell.type_text(typed);
        shell.quiet(Duration::from_millis(250));
        let screen = shell.screen().clone();
        let scene = Scene {
            screen: &screen,
            look,
        };
        picture.save(&[scene], &folder.join(format!("{file}-azul.png")))?;
    }
    Ok(())
}

fn open(home: &Home, line: &str, key: &str) -> io::Result<Shell> {
    let mut shell = Shell::sized(home, ROWS, COLUMNS)?;
    // The index of this home is made a moment after the shell starts.
    home.nosh(&["locate", "--refresh"])?;
    shell.type_text(line);
    shell.send(&keys(key));
    shell.quiet(Duration::from_millis(250));
    Ok(shell)
}

/// The home of somebody in the middle of a test.
pub fn engagement(theme: &str) -> io::Result<Home> {
    let mut home = Home::plain()?;
    let (accent, anchor, mine) = match theme {
        "dark" => ("#f75e7d", "#4fb3f9", "#60a5fa"),
        _ => ("#d11f42", "#0a6cba", "#2563cf"),
    };
    home.write(
        ".zshrc",
        &format!(
            "PS1='%F{{{accent}}}\u{f165d}%f  %F{{{anchor}}}%~%f %F{{{mine}}}❯%f '\n\
             HISTFILE=~/.zsh_history HISTSIZE=10000 SAVEHIST=10000\n\
             setopt share_history hist_ignore_space\n\
             NOSH_TARGETS=$'10.10.11.42\\ndc01.olmeca.htb\\nweb01.olmeca.htb\\n10.10.11.0/24'\n\
             TARGET=10.10.11.42\n\
             source $NOSH_LAB_PLUGIN\n\
             cd ~/olmeca\n"
        ),
    )?;
    home.write(".zsh_history", &history())?;
    let lists = std::fs::read_to_string(nosh_lab::repo().join("specs/datos/wordlists.json"))?;
    for (at, line) in lists.lines().enumerate() {
        let part = |name: &str| {
            line.split_once(name)
                .and_then(|(_, rest)| rest.split('"').next())
        };
        if let (Some("seclists"), Some(path)) = (part("{\"root\":\""), part("\"path\":\""))
            && !path.ends_with('/')
        {
            home.write(&format!("SecLists/{path}"), &words(path, at))?;
        }
    }
    home.write("SecLists/rockyou.txt", &words("rockyou", 91))?;
    for file in [
        "olmeca/scans/full.nmap",
        "olmeca/scans/full.gnmap",
        "olmeca/scans/full.xml",
        "olmeca/scans/udp.nmap",
        "olmeca/scans/ferox.log",
        "olmeca/loot/sam.txt",
        "olmeca/loot/ntds.dit.ntds",
        "olmeca/notas.md",
        "olmeca/targets.txt",
        "tolteca/scans/inicial.nmap",
        "tolteca/reporte/borrador.md",
        "Dev/nmap-olmeca/src/main.py",
        "Documents/reporte-olmeca.docx",
    ] {
        home.write(file, REPORT)?;
    }
    home.write(
        ".local/state/nosh/folders",
        &[
            "olmeca/scans",
            "tolteca/reporte",
            "SecLists/Passwords",
            "Dev/nmap-olmeca",
        ]
        .iter()
        .enumerate()
        .map(|(at, f)| {
            format!(
                "{} {} {}/{f}\0",
                9 - at,
                1_798_000_000,
                home.path().display()
            )
        })
        .collect::<String>(),
    )?;
    for tool in [
        "ffuf",
        "nxc",
        "nmap",
        "smbclient",
        "hashcat",
        "impacket-GetUserSPNs",
        "bat",
    ] {
        home.tool(tool, "")?;
    }
    home.set("NOSH_THEME", theme);
    Ok(home)
}

const REPORT: &str = "\
# Nmap 7.98 scan initiated Sat Dec 26 14:02:11 2026 as: nmap -sC -sV -p- -oA scans/full 10.10.11.42
Nmap scan report for olmeca.htb (10.10.11.42)
Host is up (0.043s latency).
Not shown: 65530 closed tcp ports (conn-refused)
PORT     STATE SERVICE      VERSION
22/tcp   open  ssh          OpenSSH 9.6p1 Ubuntu
80/tcp   open  http         nginx 1.24.0
88/tcp   open  kerberos-sec Microsoft Windows Kerberos
445/tcp  open  microsoft-ds
8443/tcp open  ssl/https-alt
";

fn words(path: &str, seed: usize) -> String {
    let base: &[&str] = if path.contains("DNS") {
        &[
            "www", "mail", "ftp", "webmail", "smtp", "ns1", "vpn", "dev", "api", "portal",
            "intranet",
        ]
    } else if path.contains("Passw") || path.contains("rock") {
        &[
            "123456", "password", "qwerty", "iloveyou", "princesa", "mexico", "america", "chivas",
            "tequiero",
        ]
    } else if path.contains("User") {
        &[
            "root",
            "admin",
            "test",
            "guest",
            "administrador",
            "oracle",
            "ftp",
            "pi",
            "puppet",
            "azureuser",
        ]
    } else {
        &[
            "cgi-bin",
            "images",
            "admin",
            "includes",
            "modules",
            "templates",
            "media",
            "login",
            "api",
            "backup",
        ]
    };
    let count = 40 + seed * 7919 % 29_000;
    let mut out = String::new();
    for at in 0..count {
        out.push_str(base[at % base.len()]);
        if at >= base.len() {
            out.push_str(&(at / base.len()).to_string());
        }
        out.push('\n');
    }
    out
}

fn history() -> String {
    let lines = [
        "nmap -sC -sV -p- -oA scans/full 10.10.11.42",
        "nxc smb 10.10.11.42 -u guest -p '' --shares",
        "smbclient -N -L //10.10.11.42",
        "smbclient //10.10.11.42/respaldos -U 'olmeca.htb/svc_web'",
        "ffuf -u https://olmeca.htb/FUZZ -w ~/SecLists/Discovery/Web-Content/raft-medium-directories.txt -mc 200,301",
        "impacket-GetUserSPNs olmeca.htb/svc_web -dc-ip 10.10.11.42 -request",
        "hashcat -m 13100 loot/tgs.txt ~/SecLists/rockyou.txt",
        "nxc smb 10.10.11.0/24 --gen-relay-list loot/relay.txt",
        "bat scans/full.nmap",
        "git status",
        "nxc smb 10.10.11.42 -u svc_web -p \"$PASS\" -M spider_plus",
        "for i in {1..254}; do ping -c1 -W1 10.10.11.$i | grep 'bytes from' & done",
    ];
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let mut out = String::new();
    for (at, line) in lines.iter().cycle().take(lines.len() * 2).enumerate() {
        let ago = (lines.len() * 2 - at) as u64 * 9_000;
        out.push_str(&format!(": {}:0;{line}\n", now - ago));
    }
    out
}
