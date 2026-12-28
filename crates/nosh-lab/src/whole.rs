//! `nosh-lab day FOLDER`: a shell like yours with everything on, as pictures. One sheet
//! of its first minute, and one picture for each feature.
//!
//! The tools only write what the real ones could say, the tunnel is a made up
//! interface in a network that goes nowhere, and the home is a temporary one
//! with a copy of your files.

use nosh_lab::{Home, Look, Picture, Scene, Shell, keys};
use std::io;
use std::path::Path;
use std::time::Duration;

/// `config/ejemplo-clasico.toml`.
pub const CLASSIC: &str = "mark = \"logo\"\naccent = \"blue\"\n";

const TOOLS: &[(&str, &str)] = &[
    (
        "nmap",
        "sleep 0.3\necho 'PORT     STATE SERVICE      VERSION\n80/tcp   open  http         nginx 1.24.0\n88/tcp   open  kerberos-sec Microsoft Windows Kerberos\n445/tcp  open  microsoft-ds'",
    ),
    (
        "nxc",
        "echo \"SMB  10.10.11.42  445  DC01  [+] olmeca.htb\\\\svc_web:$6\"",
    ),
    ("ffuf", "sleep 0.2; exit 1"),
    ("gobuster", ""),
];

/// A tunnel up, in a network without anything else, and nobody is root there.
const TUNNEL: &str = "ip link add tun0 type dummy && ip addr add 10.10.14.7/23 dev tun0 && ip link set tun0 up && ip route add 10.10.0.0/16 dev tun0; exec unshare --user --map-user=1000 --map-group=1000 \"$@\"";

struct Theme {
    name: &'static str,
    background: &'static str,
    look: Look,
}

fn themes() -> [Theme; 2] {
    let (mut dark, mut light) = (Look::DARK, Look::LIGHT);
    (dark.cursor, light.cursor) = (0x60a5fa, 0x2563cf);
    [
        Theme {
            name: "oscuro",
            background: "rgb:1616/1818/1d1d",
            look: dark,
        },
        Theme {
            name: "claro",
            background: "rgb:fafa/fafa/fbfb",
            look: light,
        },
    ]
}

pub fn home(background: &str) -> io::Result<Home> {
    let mut home = Home::like_yours()?;
    home.background = Some(background.to_owned());
    home.write(".config/nosh/config.toml", CLASSIC)?;
    for (name, text) in TOOLS {
        home.tool(name, text)?;
    }
    // `bin` goes first also after your own `.zshrc` has touched `PATH`.
    home.append(".zshrc", "path=( ~/bin $path )\ncd ~/olmeca\n")?;
    for list in [
        "Discovery/Web-Content/common.txt",
        "Discovery/Web-Content/big.txt",
        "Discovery/Web-Content/raft-medium-directories.txt",
        "Discovery/Web-Content/raft-medium-files.txt",
        "Discovery/Web-Content/raft-small-words.txt",
        "Discovery/DNS/subdomains-top1million-20000.txt",
        "Usernames/Names/names.txt",
        "Passwords/Leaked-Databases/rockyou-75.txt",
    ] {
        home.write(
            &format!("SecLists/{list}"),
            &"admin\nlogin\napi\nbackup\nimages\nportal\n".repeat(400),
        )?;
    }
    for (file, text) in [
        ("olmeca/scans/full.nmap", "22/tcp open ssh\n"),
        ("olmeca/scans/udp.nmap", "161/udp open snmp\n"),
        (
            "olmeca/loot/hashes.txt",
            "$krb5tgs$23$*svc_web$OLMECA.HTB$\n",
        ),
        ("olmeca/loot/ntds.txt", "x\n"),
        ("olmeca/reporte.md", "# Olmeca\n"),
        ("olmeca/nmap/todos.nmap", "22/tcp open ssh\n"),
    ] {
        home.write(file, text)?;
    }
    home.inside = ["unshare", "-rn", "sh", "-c", TUNNEL, "sh"]
        .map(str::to_owned)
        .to_vec();
    Ok(home)
}

fn run(shell: &mut Shell, line: &str) {
    shell.type_text(line);
    shell.send(b"\r");
    shell.quiet(Duration::from_millis(500));
}

fn press(shell: &mut Shell, text: &str) {
    shell.send(&keys(text));
    shell.quiet(Duration::from_millis(250));
}

struct Camera<'a> {
    picture: &'a Picture,
    folder: &'a Path,
    theme: &'a Theme,
}

impl Camera<'_> {
    fn save(&self, screens: &[vt100::Screen], name: &str) -> io::Result<()> {
        let look = self.theme.look;
        let scenes: Vec<Scene<'_>> = screens
            .iter()
            .map(|screen| Scene { screen, look })
            .collect();
        let file = format!("{name}-{}.png", self.theme.name);
        self.picture.save(&scenes, &self.folder.join(file))
    }

    fn shot(&self, shell: &Shell, name: &str) -> io::Result<()> {
        self.save(&[shell.screen().clone()], name)
    }
}

pub fn take(folder: &str) -> io::Result<()> {
    let picture = Picture::new(30.0)?;
    for theme in &themes() {
        let camera = Camera {
            picture: &picture,
            folder: Path::new(folder),
            theme,
        };
        minute(&camera)?;
        line(&camera)?;
        completion(&camera)?;
        pickers(&camera)?;
        engagement(&camera)?;
        wizard(&camera)?;
    }
    Ok(())
}

/// The first minute with nosh.
fn minute(camera: &Camera<'_>) -> io::Result<()> {
    let home = home(camera.theme.background)?;
    let mut shell = Shell::sized(&home, 38, 112)?;
    run(&mut shell, "eng new olmeca --scope 10.10.11.0/24");
    run(&mut shell, "target set 10.10.11.42");
    run(&mut shell, "nmap -sC -sV -p- $TARGET -oA scans/full");
    run(
        &mut shell,
        "nxc smb $TARGET -u svc_web -p 'Verano2026!' --shares",
    );
    run(&mut shell, "grep nxc ~/.zsh_history");
    run(
        &mut shell,
        "ffuf -u http://$TARGET/FUZZ -w ~/SecLists/Discovery/Web-Content/common.txt",
    );
    run(&mut shell, "cd scans");
    run(&mut shell, "ls");
    shell.type_text("nmap -sU --top-ports 100 $TARGET -oA udp");
    camera.shot(&shell, "0-primer-minuto")
}

/// A line that is right and one that is not.
fn line(camera: &Camera<'_>) -> io::Result<()> {
    let home = home(camera.theme.background)?;
    let mut shell = Shell::sized(&home, 12, 112)?;
    run(&mut shell, "eng new olmeca 10.10.11.42");
    press(&mut shell, "^L");
    for line in [
        "sudo nmap -sC -sV -p 80,443 10.10.11.42 10.10.12.9 -oA scans/web | tee web.txt ",
        "hashcat -m 13100 loot/hashes.txt ~/SecLists/Passwords/Leaked-Databases/rockyou-75.txt -r best64.rule ",
        "curl -sk https://portal.olmeca.htb:8443/login -d 'user=admin&password=Otono#2026' -x 127.0.0.1:8080 ",
        "gobuster dir -u http://$TARGET/ -w ~/SecLists/common.txt --treads 50 -o \"salida.txt",
    ] {
        shell.type_text(line);
        shell.quiet(Duration::from_millis(200));
        if !line.starts_with("gobuster") {
            press(&mut shell, "^C");
        }
    }
    camera.shot(&shell, "1-linea")
}

fn completion(camera: &Camera<'_>) -> io::Result<()> {
    let home = home(camera.theme.background)?;
    let mut shell = Shell::sized(&home, 20, 112)?;
    run(&mut shell, "target set 10.10.11.42");
    let mut take = |keys: &[&str], name: &str| -> io::Result<()> {
        press(&mut shell, "^L");
        for each in keys {
            press(&mut shell, each);
        }
        camera.shot(&shell, name)?;
        press(&mut shell, "^G");
        press(&mut shell, "^U");
        press(&mut shell, "^U");
        Ok(())
    };
    take(&["gobuster dir -", "^I"], "2-tab-flags")?;
    take(&["ffuf -u http://$TARGET/FUZZ -w ", "^I"], "3-tab-valores")?;
    take(&["hashcat -m kerbe", "^I", "^I"], "4-tab-tabla")?;
    take(&["nmap servicios", "^X^T", "80,445"], "5-plantilla")
}

fn pickers(camera: &Camera<'_>) -> io::Result<()> {
    let home = home(camera.theme.background)?;
    let mut shell = Shell::sized(&home, 24, 112)?;
    home.nosh(&["locate", "--refresh"])?;
    for line in [
        "target set 10.10.11.42",
        "nmap -sV $TARGET",
        "cd scans",
        "cd ..",
    ] {
        run(&mut shell, line);
    }
    let mut take = |line: &str, keys: &[&str], name: &str| -> io::Result<()> {
        press(&mut shell, "^L");
        shell.type_text(line);
        for each in keys {
            press(&mut shell, each);
        }
        camera.shot(&shell, name)?;
        press(&mut shell, "\\e");
        press(&mut shell, "^U");
        Ok(())
    };
    take(
        "gobuster dir -u http://$TARGET -w ",
        &["\\ei", "raft"],
        "6-wordlists",
    )?;
    take("cat ", &["^T", "olmeca scan"], "7-locate")?;
    take("", &["^R"], "8-historial")
}

/// The same target in two terminals, and what stays written.
fn engagement(camera: &Camera<'_>) -> io::Result<()> {
    let home = home(camera.theme.background)?;
    let mut one = Shell::sized(&home, 9, 100)?;
    let mut two = Shell::sized(&home, 7, 100)?;
    run(&mut one, "eng new olmeca --scope 10.10.11.0/24");
    run(&mut one, "target set 10.10.11.42");
    two.quiet(Duration::from_millis(300));
    two.type_text("echo $TARGET $LHOST $NOSH_ENG");
    two.quiet(Duration::from_millis(100));
    camera.save(
        &[one.screen().clone(), two.screen().clone()],
        "9-dos-terminales",
    )?;
    drop((one, two));
    let mut shell = Shell::sized(&home, 44, 112)?;
    for line in [
        "nmap -sC -sV -p- $TARGET -oA scans/full",
        "nxc smb $TARGET -u svc_web -p 'Verano2026!' --shares",
        "note firma SMB apagada, probar relay",
        "ffuf -u http://$TARGET/FUZZ -w ~/SecLists/Discovery/Web-Content/common.txt",
        "nosh log mark 2 credenciales válidas en el DC",
    ] {
        run(&mut shell, line);
    }
    press(&mut shell, "^L");
    run(&mut shell, "nosh log");
    camera.shot(&shell, "10-bitacora")?;
    press(&mut shell, "^L");
    run(
        &mut shell,
        "nosh log export -o reporte.md; command cat reporte.md",
    );
    camera.shot(&shell, "13-reporte")?;
    drop(shell);
    let mut shell = Shell::sized(&home, 10, 112)?;
    run(
        &mut shell,
        "nxc smb $TARGET -u svc_web -p 'Otono#2026' --shares",
    );
    run(&mut shell, "tail -2 ~/.zsh_history");
    press(&mut shell, "\\e[A");
    press(&mut shell, "\\e[A");
    camera.shot(&shell, "11-secreto")
}

fn wizard(camera: &Camera<'_>) -> io::Result<()> {
    let home = home(camera.theme.background)?;
    let mut shell = Shell::sized(&home, 24, 80)?;
    shell.type_text("nosh config --tui");
    shell.send(b"\r");
    shell.until(5, |s| {
        s.screen().alternate_screen() && s.text().contains("enter")
    });
    // First, what the font has. Then the VPN, which is the third, to the left.
    press(&mut shell, "1");
    press(&mut shell, "\\e[B");
    press(&mut shell, "\\e[B");
    press(&mut shell, " ");
    press(&mut shell, "\\e[D");
    shell.quiet(Duration::from_millis(200));
    camera.shot(&shell, "12-asistente")?;
    press(&mut shell, "^C");
    Ok(())
}
