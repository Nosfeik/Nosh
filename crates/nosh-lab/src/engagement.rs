//! Pictures of an engagement: the target in two terminals, the log, the
//! report, and a line before and after the history.

use nosh_lab::{Home, Look, Picture, Scene, Shell};
use std::io;
use std::path::Path;
use std::time::Duration;

/// They only write what the real ones could say: nothing is scanned.
const TOOLS: &[(&str, &str)] = &[
    (
        "nmap",
        "sleep 0.4\necho 'PORT     STATE SERVICE\n22/tcp   open  ssh\n445/tcp  open  microsoft-ds\n8443/tcp open  https-alt'",
    ),
    (
        "nxc",
        "echo 'SMB  10.10.11.42  445  DC01  [*] Windows Server 2022'\necho \"SMB  10.10.11.42  445  DC01  [+] olmeca.htb\\\\svc_web:$6\"",
    ),
    ("ffuf", "sleep 0.2; exit 1"),
    ("curl", "echo '{\"user\":\"svc_web\",\"admin\":true}'"),
];

pub fn take(folder: &str) -> io::Result<()> {
    let folder = Path::new(folder);
    let picture = Picture::new(34.0)?;
    for (name, theme, look) in [
        ("oscuro", "dark", Look::DARK),
        ("claro", "light", Look::LIGHT),
    ] {
        let home = home(theme)?;
        let save = |shells: &[&Shell], file: &str| {
            let scenes: Vec<Scene<'_>> = shells
                .iter()
                .map(|s| Scene {
                    screen: s.screen(),
                    look,
                })
                .collect();
            picture.save(&scenes, &folder.join(format!("{file}-{name}.png")))
        };
        // The same target in both, without touching the second one.
        let mut one = Shell::sized(&home, 9, 66)?;
        let mut two = Shell::sized(&home, 14, 66)?;
        run(
            &mut one,
            "eng new olmeca --scope '10.10.11.0/24,*.olmeca.htb'",
        );
        run(&mut one, "eng set DOMAIN=olmeca.htb LHOST=10.10.14.7");
        run(&mut one, "target set 10.10.11.42");
        run(&mut one, "target set 10.10.12.9");
        run(&mut one, "target set 10.10.11.42");
        run(&mut two, "echo $TARGET $DOMAIN $LHOST");
        run(&mut two, "eng");
        save(&[&one, &two], "1-dos-terminales")?;
        drop((one, two));

        let mut shell = Shell::sized(&home, 24, 92)?;
        run(&mut shell, "nmap -sC -sV -p- $TARGET -oA scans/full");
        run(
            &mut shell,
            "note 445 abierto y firma SMB apagada, probar relay",
        );
        run(
            &mut shell,
            "ffuf -u https://portal.olmeca.htb/FUZZ -w ~/lists/common.txt",
        );
        run(
            &mut shell,
            "nosh log keep nxc smb $TARGET -u svc_web -p 'Verano2026!' --shares",
        );
        run(
            &mut shell,
            "nosh log mark Credenciales de svc_web válidas en el DC",
        );
        run(
            &mut shell,
            concat!(
                "curl -s https://portal.olmeca.htb/api/me -H 'Authorization: Bearer ",
                "eyJhbGciOi.eyJzdWIi.c2ln' | jq ."
            ),
        );
        run(&mut shell, "clear");
        run(&mut shell, "nosh log");
        run(&mut shell, "nosh log --failed");
        save(&[&shell], "2-bitacora")?;
        drop(shell);

        let mut shell = Shell::sized(&home, 50, 118)?;
        run(&mut shell, "nosh log export -o reporte.md; cat reporte.md");
        save(&[&shell], "3-reporte")?;
        drop(shell);

        let mut shell = Shell::sized(&home, 13, 82)?;
        let line = "nxc smb 10.10.11.42 -u svc_web -p 'Verano2026!' --shares";
        run(&mut shell, line);
        run(&mut shell, "grep ^nxc ~/.zsh_history");
        shell.send(b"\x1b[A");
        shell.settle();
        shell.send(b"\x1b[A");
        shell.settle();
        shell.enter();
        shell.settle();
        save(&[&shell], "4-historial")?;
    }
    Ok(())
}

fn run(shell: &mut Shell, line: &str) {
    shell.type_text(line);
    shell.send(b"\r");
    shell.quiet(Duration::from_millis(600));
}

fn home(theme: &str) -> io::Result<Home> {
    let mut home = Home::plain()?;
    let prompt = if theme == "dark" {
        "#60a5fa"
    } else {
        "#2563cf"
    };
    home.write(
        ".zshrc",
        &format!(
            "PS1='%F{{{prompt}}}❯%f '\nHISTFILE=~/.zsh_history HISTSIZE=1000 SAVEHIST=1000\n\
             setopt inc_append_history\nmkdir -p ~/olmeca/scans && cd ~/olmeca\n\
             source $NOSH_LAB_PLUGIN\n"
        ),
    )?;
    home.write("lists/common.txt", "")?;
    home.real(&["cat", "clear", "grep", "mkdir", "sleep"])?;
    for (tool, does) in TOOLS {
        home.tool(tool, does)?;
    }
    home.set("NOSH_THEME", theme);
    Ok(home)
}
