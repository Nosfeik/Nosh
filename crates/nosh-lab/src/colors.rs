//! `nosh-lab colors FOLDER [NOSH]`: the lines the colors are judged with, in
//! dark and light, under several accents and with sixteen colors. With another
//! `nosh` (one built before a change), its colors go over the ones of now.
//! Nothing runs: each line is typed and left with Ctrl+C.

use nosh_lab::{Home, Look, Picture, Scene, Shell};
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

const LINES: &[&str] = &[
    "sudo nmap -p- --open -sS --min-rate 5000 -n -Pn 192.168.1.254",
    "nmap -sCV -p22,80,445 10.10.11.42 -oN scans/target.nmap",
    "ffuf -u http://app.corp.htb/FUZZ -w /usr/share/seclists/Discovery/Web-Content/common.txt -mc 200,301 -t 50",
    "curl -sk -H 'Authorization: Bearer $TOKEN' \"https://api.corp.htb/v1/users?id=1\" | jq .",
    "nxc smb 10.10.11.0/24 -u administrator -p 'Winter2026!' --shares",
    "hydra -l admin -P rockyou.txt ssh://10.10.11.42:2222",
    "adb shell am start -n com.example.app/.MainActivity",
    "export LHOST=10.10.14.7; nc -lvnp 4444",
    "for h in $(cat hosts.txt); do ping -c1 $h; done",
    "grep -rn \"password\" ./src > out.txt 2>&1",
    "nmpa -sV 10.10.11.42",
    "nmap --no-such-flag 10.10.11.42",
    "cat /etc/passwd | cut -d: -f1 # users",
    "git commit -m \"fix: parser\" && git push",
    "sqlmap -u \"http://10.10.11.42/item.php?id=1\" --batch --dbs",
    "echo \"aGVsbG8gd29ybGQ=\" | base64 -d",
    // With a target: its own look, and one that is not it.
    "nmap -sV 10.10.11.42 10.10.11.43 --exclude $LHOST",
];

/// Theirs, mine, options and an error in one line: what has to be told apart
/// with any accent.
const SHORT: &str = "sudo nmap -p 22,80 10.10.11.42 10.10.14.7 --no-such -oX $OUT 2>/dev/null";

/// They do nothing: only their names matter.
const TOOLS: &[&str] = &[
    "sudo", "nmap", "ffuf", "curl", "jq", "nxc", "hydra", "adb", "nc", "cat", "ping", "grep",
    "cut", "git", "sqlmap", "base64",
];

const FILES: &[&str] = &["scans/x", "rockyou.txt", "hosts.txt", "src/x"];

const WORDLIST: &str = "seclists/Discovery/Web-Content/common.txt";

const ACCENTS: &[&str] = &["wallpaper", "blue", "teal", "orange"];
const ALL: &[&str] = &[
    "wallpaper",
    "mono",
    "blue",
    "teal",
    "green",
    "yellow",
    "orange",
    "red",
    "pink",
    "purple",
    "slate",
    "#7dd3fc",
    "#d4ff00",
    "#8b0000",
    "#1d2f6f",
];

/// The sixteen colors of a terminal nobody has touched: kitty's own.
const SIXTEEN: [u32; 16] = [
    0x000000, 0xcc0403, 0x19cb00, 0xcecb00, 0x0d73cc, 0xcb1ed1, 0x0dcdcd, 0xdddddd, 0x767676,
    0xf2201f, 0x23fd00, 0xfffd00, 0x1a8fff, 0xfd28ff, 0x14ffff, 0xffffff,
];

/// How a shell of the sheets is.
struct Shot<'a> {
    theme: &'a str,
    accent: &'a str,
    /// What goes over the lines.
    title: &'a str,
    lines: &'a [&'a str],
    columns: u16,
    nosh: Option<&'a str>,
    /// Its config file.
    config: String,
    /// As `NOSH_COLORS` says it.
    depth: &'a str,
}

pub fn take(folder: &str, other: Option<&str>) -> io::Result<()> {
    let folder = Path::new(folder);
    let picture = Picture::new(30.0)?;
    // Styles to try before they are nosh's.
    let config = std::env::var("NOSH_LAB_CONFIG").unwrap_or_default();
    let base = |title, theme| Shot {
        theme,
        accent: "blue",
        title,
        lines: LINES,
        columns: 66,
        nosh: None,
        config: config.clone(),
        depth: "24",
    };
    let kitty = |theme: &str| {
        let mut look = if theme == "light" {
            Look::LIGHT
        } else {
            Look::DARK
        };
        look.cursor = look.background;
        look
    };
    let save = |shots: &[(Shot<'_>, Look)], name: &str| {
        let screens: io::Result<Vec<_>> = shots.iter().map(|(s, _)| s.screen()).collect();
        let screens = screens?;
        let scenes: Vec<Scene<'_>> = screens
            .iter()
            .zip(shots)
            .map(|(screen, (_, look))| Scene {
                screen,
                look: *look,
            })
            .collect();
        picture.save(&scenes, &folder.join(name))
    };
    for (theme, spanish) in [("dark", "oscuro"), ("light", "claro")] {
        let mut shots = Vec::new();
        if other.is_some() {
            let before = Shot {
                nosh: other,
                config: String::new(),
                ..base("antes", theme)
            };
            shots.push((before, kitty(theme)));
        }
        shots.push((base("ahora", theme), kitty(theme)));
        save(&shots, &format!("lineas-{spanish}.png"))?;
        for (accents, line, columns, name) in [
            (ACCENTS, &LINES[..1], 74, "acentos"),
            (ALL, &[SHORT][..], 88, "acentos-todos"),
        ] {
            let shots: Vec<_> = accents
                .iter()
                .map(|accent| {
                    let shot = Shot {
                        accent,
                        lines: line,
                        columns,
                        ..base(accent, theme)
                    };
                    (shot, kitty(theme))
                })
                .collect();
            save(&shots, &format!("{name}-{spanish}.png"))?;
        }
        for commands in ["soft", "marked"] {
            let shot = Shot {
                config: format!("commands = \"{commands}\"\n"),
                ..base(commands, theme)
            };
            save(
                &[(shot, kitty(theme))],
                &format!("{commands}-{spanish}.png"),
            )?;
        }
    }
    let plain = |background, text| Look {
        background,
        text,
        cursor: background,
        palette: SIXTEEN,
    };
    let sixteen = |nosh, title| {
        let shot = Shot {
            nosh,
            ..base(title, "ansi")
        };
        (shot, plain(0x000000, 0xdddddd))
    };
    let mut shots = Vec::new();
    if other.is_some() {
        shots.push(sixteen(other, "antes"));
    }
    shots.push(sixteen(None, "ahora"));
    save(&shots, "dieciseis-colores.png")?;
    let light = (base("fondo claro", "ansi"), Look::LIGHT);
    let stock = (base("los 16 de la kitty", "ansi"), kitty("dark"));
    save(&[light, stock], "dieciseis-otros.png")?;
    let fewer = |theme| {
        let shot = Shot {
            depth: "256",
            ..base("256 colores", theme)
        };
        (shot, kitty(theme))
    };
    save(&[fewer("dark"), fewer("light")], "256-colores.png")
}

impl Shot<'_> {
    fn screen(&self) -> io::Result<vt100::Screen> {
        let mut home = Home::empty()?;
        // The target is set for the last line only, by the prompt before it.
        home.write(
            ".zshrc",
            &format!(
                "setopt interactive_comments\nTOKEN=x LHOST=10.10.14.7 OUT=~/scans\n\
                 print -P '%B{}%b'\nPS1='%F{{8}}❯%f '\nn=0\n\
                 precmd() {{ (( ++n == {} )) && TARGET=10.10.11.42 }}\n\
                 source $NOSH_LAB_PLUGIN\n",
                self.title,
                LINES.len(),
            ),
        )?;
        home.write(".config/nosh/config.toml", &self.config)?;
        for file in FILES {
            home.write(file, "")?;
        }
        for tool in TOOLS {
            home.tool(tool, "")?;
        }
        home.set("NOSH_THEME", self.theme)
            .set("NOSH_ACCENT", self.accent)
            .set("NOSH_COLORS", self.depth);
        if self.lines.len() > 1 {
            home.set("NOSH_PROMPT", "0");
        }
        if let Some(nosh) = self.nosh {
            home.set("NOSH_BIN", nosh);
        }
        shared(&mut home)?;
        let mut shell = Shell::sized(&home, 72, self.columns)?;
        for (number, line) in self.lines.iter().enumerate() {
            shell.paste(line);
            // What was pasted stops being marked, and the last word is done.
            shell.send(b" ");
            shell.settle();
            if number + 1 < self.lines.len() {
                shell.send(b"\x03");
                shell.settle();
            }
        }
        // The overlay leaves a folder nobody can enter, and the home could not
        // be removed.
        let inner = home.path().join("work/work");
        if inner.is_dir() {
            std::fs::set_permissions(inner, PermissionsExt::from_mode(0o700))?;
        }
        Ok(shell.screen().clone())
    }
}

/// `/usr/share` with a wordlist where every distribution for this work has it,
/// only for the shells of this home.
fn shared(home: &mut Home) -> io::Result<()> {
    if Path::new("/usr/share").join(WORDLIST).exists() {
        return Ok(());
    }
    home.write(&format!("share/{WORDLIST}"), "")?;
    home.write("work/.keep", "")?;
    let of = |name: &str| home.path().join(name).display().to_string();
    let mount = format!(
        "mount -t overlay overlay -o userxattr,lowerdir=/usr/share,upperdir={},workdir={} /usr/share && exec \"$@\"",
        of("share"),
        of("work")
    );
    let words = [
        "unshare",
        "--user",
        "--map-current-user",
        "--keep-caps",
        "--mount",
        "sh",
        "-c",
        &mount,
        "sh",
    ];
    home.inside = words.map(str::to_owned).to_vec();
    Ok(())
}
