//! The prompt in the situations of its design, in real shells, beside the
//! drawing of each one.
//!
//! `nosh-lab scene THEME KEY=VALUE... -- NAME...` writes the rows of some of
//! them, with their colors: it can run in a container, for the ones that need
//! one. `nosh-lab photos-prompt FOLDER [ROWS]` puts all together.

use nosh_lab::{Home, Look, Picture, Scene, Shell};
use std::io;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

const COLUMNS: u16 = 80;
/// Who runs it: with `ip`, and as root in a network and names of its own.
const INSIDE: &str = r#"
ip link add tun0 type dummy
ip link add proton0 type dummy
main=$$
( while kill -0 $main 2>/dev/null; do
    for way in up down; do
      [ -e "$HOME/net.$way" ] || continue
      rm "$HOME/net.$way"
      [ $way = up ] && ip addr replace 10.10.14.7/23 dev tun0
      ip link set tun0 $way
      [ $way = up ] && ip route replace 10.10.0.0/16 dev tun0
    done
    if [ -e "$HOME/net.second" ]; then
      rm "$HOME/net.second"
      ip addr replace 10.2.0.2/32 dev proton0
      ip link set proton0 up
    fi
    sleep 0.05
  done ) &
if [ -n "$LAB_ETC" ]; then
  mkdir -p "$HOME/etc"
  cp /etc/passwd /etc/group /etc/hosts /etc/os-release /etc/localtime "$HOME/etc" 2>/dev/null
  cp -r /etc/zsh "$HOME/etc" 2>/dev/null
  [ -n "$LAB_USER" ] && sed -i "s/^[^:]*:x:1000:/$LAB_USER:x:1000:/" "$HOME/etc/passwd"
  mount --bind "$HOME/etc" /etc
fi
if [ -n "$LAB_USER" ]; then
  mkdir -p "$HOME/var/tmp" "$HOME/var/www/html"
  touch "$HOME/var/www/html/config.php"
  mount --bind /var/tmp "$HOME/var/tmp" && mount --rbind "$HOME/var" /var
fi
mount -t tmpfs tmpfs /tmp && touch /tmp/poc.py
[ -n "$LAB_HOST" ] && hostname "$LAB_HOST"
[ -n "$LAB_ROOT" ] && exec "$@"
exec unshare --user --map-user=1000 --map-group=1000 "$@"
"#;

/// Name in the design, what runs first, and what is left written.
struct Situation<'a> {
    name: &'a str,
    before: &'a [&'a str],
    text: &'a str,
    /// Variables of [`INSIDE`].
    needs: &'a [(&'a str, &'a str)],
}

const TARGET: &str = "TARGET=10.10.11.42 NOSH_ENG=olmeca NOSH_ENG_DIR=~/olmeca";

const SITUATIONS: &[Situation<'static>] = &[
    Situation {
        name: "",
        before: &[
            "+cd ~/olmeca/scans",
            "nmap -sC -sV -p- 10.10.11.42 -oA full",
            "smbclient -N -L //10.10.11.42",
        ],
        text: "nxc smb 10.10.11.42 --shares",
        needs: &[],
    },
    Situation {
        name: "Nada puesto",
        before: &["-"],
        text: "nosh eng new olmeca",
        needs: &[],
    },
    Situation {
        name: "VPN arriba",
        before: &["+TARGET=; cd ~/olmeca"],
        text: "target set 10.10.11.42",
        needs: &[],
    },
    Situation {
        name: "Con target",
        before: &["+cd ~/olmeca/scans"],
        text: "nmap -sC -sV -p- $TARGET -oA full",
        needs: &[],
    },
    Situation {
        name: "Falló",
        before: &["+cd ~/olmeca/scans", "+false"],
        text: "",
        needs: &[],
    },
    Situation {
        name: "Tardó",
        // Nobody waits four minutes for a picture.
        before: &["+cd ~/olmeca/scans", "+(( _nosh_p_since -= 252 ))"],
        text: "less full.nmap",
        needs: &[],
    },
    Situation {
        name: "Dos escaneos atrás",
        before: &["+cd ~/olmeca/scans", "+sleep 60 & sleep 60 &"],
        text: "tail -f ferox.log",
        needs: &[],
    },
    Situation {
        name: "Se cayó la VPN",
        before: &["+cd ~/olmeca/scans", "down"],
        text: "",
        needs: &[],
    },
    Situation {
        name: "En Exegol, orden larga",
        before: &["+cd ~/olmeca/scans"],
        text: "impacket-GetUserSPNs olmeca.htb/svc_web:Otono2026 -dc-ip 10.10.11.42",
        needs: &[("container", "")],
    },
    Situation {
        name: "En Exegol",
        before: &["+cd ~/olmeca/scans"],
        text: "",
        needs: &[("container", "")],
    },
    Situation {
        name: "Por SSH en la víctima",
        before: &["-", "+cd /var/www/html"],
        text: "ll config.php",
        needs: &[
            ("LAB_ETC", "1"),
            ("LAB_USER", "www-data"),
            ("LAB_HOST", "web01"),
        ],
    },
    Situation {
        name: "Root",
        before: &["-", "+cd /etc"],
        text: "nvim hosts",
        needs: &[("LAB_ETC", "1"), ("LAB_ROOT", "1")],
    },
    Situation {
        name: "Fuera de la carpeta del engagement",
        before: &["+cd /tmp"],
        text: "python poc.py",
        needs: &[],
    },
    Situation {
        name: "En un repo",
        before: &["-", "+cd ~/Dev/nosh/crates"],
        text: "cargo test",
        needs: &[],
    },
    Situation {
        name: "46 columnas",
        before: &["+cd ~/olmeca/exploits/webapp"],
        text: "python poc.py",
        needs: &[],
    },
];

/// Tools that only write what the real one would, or nothing.
const TOOLS: &[(&str, &str)] = &[
    (
        "nmap",
        "cat <<'E'\nPORT     STATE SERVICE      VERSION\n80/tcp   open  http         Apache httpd 2.4.62\n88/tcp   open  kerberos-sec Microsoft Windows Kerberos\n445/tcp  open  microsoft-ds\nE",
    ),
    (
        "smbclient",
        "echo 'session setup failed: NT_STATUS_ACCESS_DENIED'; exit 1",
    ),
    ("nxc", ""),
    ("impacket-GetUserSPNs", ""),
    ("nvim", ""),
    ("python", ""),
    ("cargo", ""),
    ("target", ""),
    ("nosh", ""),
];

fn home(theme: &str, settings: &str) -> io::Result<Home> {
    let mut home = Home::empty()?;
    home.write(".config/nosh/config.toml", settings)?;
    home.write(
        ".zshrc",
        "bindkey -e\nZLE_RPROMPT_INDENT=0\nalias ll='ls -l'\nsource $NOSH_LAB_PLUGIN\n",
    )?;
    for file in [
        "olmeca/scans/full.nmap",
        "olmeca/scans/ferox.log",
        "olmeca/exploits/webapp/poc.py",
        "olmeca/evidencias/x",
        "Dev/nosh/crates/x",
        "Dev/nosh/Cargo.toml",
        "olmeca/exploits/.python-version",
    ] {
        home.write(file, "\n")?;
    }
    home.write("olmeca/.venv/pyvenv.cfg", "version = 3.13.1\n")?;
    let repo = home.path().join("Dev/nosh");
    let git = |args: &[&str]| {
        Command::new("git")
            .args(["-c", "user.name=lab", "-c", "user.email=lab@lab"])
            .args(args)
            .current_dir(&repo)
            .output()
    };
    git(&["init", "-q", "-b", "feat/impacket-creds"])?;
    git(&["add", "-A"])?;
    git(&["commit", "-qm", "x"])?;
    home.write("Dev/nosh/Cargo.toml", "changed\n")?;
    for (name, text) in TOOLS {
        home.tool(name, text)?;
    }
    home.real(&["cat", "ls", "sleep"])?;
    home.set("NOSH_THEME", theme);
    Ok(home)
}

/// The rows of the screen with something, as escape sequences.
fn rows(shell: &Shell) -> Vec<Vec<u8>> {
    let screen = shell.screen();
    let columns = screen.size().1;
    let count = screen
        .rows(0, columns)
        .collect::<Vec<_>>()
        .iter()
        .rposition(|r| !r.trim().is_empty())
        .map_or(0, |last| last + 1);
    screen.rows_formatted(0, columns).take(count).collect()
}

/// One of them, in a shell of its own.
fn take(situation: &Situation<'_>, theme: &str, settings: &str) -> io::Result<Vec<Vec<u8>>> {
    let mut home = home(theme, settings)?;
    let boxed = Path::new("/.dockerenv").exists();
    if !boxed {
        home.inside = [
            "unshare", "-rn", "--uts", "--mount", "sh", "-c", INSIDE, "sh",
        ]
        .map(str::to_owned)
        .to_vec();
        for (name, value) in situation.needs {
            home.set(name, value);
        }
        if situation.needs.iter().any(|n| n.0 == "LAB_USER") {
            home.set("SSH_CONNECTION", "10.10.14.7 50000 10.10.11.42 22");
        }
    }
    let columns = if situation.name == "46 columnas" {
        46
    } else {
        columns()
    };
    let mut shell = Shell::sized(&home, 24, columns)?;
    let network = |shell: &mut Shell, way: &str| -> io::Result<()> {
        if !boxed {
            home.write(&format!("net.{way}"), "")?;
            shell.quiet(Duration::from_millis(400));
        }
        Ok(())
    };
    // `-` for a clean one: without a target and without a tunnel.
    let bare = situation.before.first() == Some(&"-");
    if !bare {
        network(&mut shell, "up")?;
        shell.type_text(TARGET);
        shell.enter();
    }
    let mut cleared = false;
    for command in situation.before.iter().filter(|c| **c != "-") {
        if *command == "down" {
            network(&mut shell, "down")?;
        } else if *command == "second" {
            // Another VPN, with the name its client gives it.
            network(&mut shell, "second")?;
        } else if let Some(command) = command.strip_prefix('+') {
            shell.type_text(command);
            shell.enter();
        } else {
            if !cleared {
                shell.send(b"\x0c");
                shell.settle();
                cleared = true;
            }
            shell.type_text(command);
            shell.enter();
        }
    }
    shell.quiet(Duration::from_millis(200));
    shell.type_text(situation.text);
    shell.quiet(Duration::from_millis(100));
    let mut rows = rows(&shell);
    if !cleared {
        // Only the living prompt.
        let last = shell.screen().cursor_position().0;
        let start = usize::from(last) + 1 - lines_of(&shell);
        rows.drain(..start.min(rows.len()));
    } else {
        // The empty line of the first prompt of a clean screen stays there.
        while rows.first().is_some_and(Vec::is_empty) {
            rows.remove(0);
        }
    }
    Ok(rows)
}

/// The rows from the last empty one to the cursor.
fn lines_of(shell: &Shell) -> usize {
    let rows = shell.rows();
    rows.iter().rev().take_while(|r| !r.is_empty()).count()
}

pub fn scene(args: &[String]) -> io::Result<()> {
    let (Some(theme), Some(settings), Some(name)) = (args.first(), args.get(1), args.get(2)) else {
        return Err(io::Error::other("scene THEME SETTINGS NAME"));
    };
    let found = SITUATIONS.iter().find(|s| s.name == name);
    let found = found.ok_or_else(|| io::Error::other("no such situation"))?;
    for row in take(found, theme, settings)? {
        println!("{}", String::from_utf8_lossy(&row));
    }
    Ok(())
}

/// In a container of its own, with the name Exegol would give it.
fn in_container(name: &str, theme: &str, settings: &str) -> io::Result<Vec<Vec<u8>>> {
    let container = std::env::var("NOSH_LAB_CONTAINER")
        .map_err(|_| io::Error::other("NOSH_LAB_CONTAINER: the name of one with `ip` and zsh"))?;
    let output = Command::new("docker")
        .args(["exec", "-u", "root", "-e", "NOSH_REPO=/nosh"])
        .args(["-e", "NOSH_LAB_DIR=/tmp/lab", &container])
        .args(["/nosh/target/x86_64-unknown-linux-gnu/release/nosh-lab"])
        .args(["scene", theme, settings, name])
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    let text = String::from_utf8_lossy(&output.stdout).into_owned();
    Ok(text.lines().map(|l| l.as_bytes().to_vec()).collect())
}

pub fn photos(folder: &str) -> io::Result<()> {
    let folder = Path::new(folder);
    let picture = Picture::new(26.0)?;
    let design = nosh_lab::repo().join("crates/nosh-prompt/tests/all/design");
    for (theme, name, look) in [
        ("dark", "oscuro", Look::DARK),
        ("light", "claro", Look::LIGHT),
    ] {
        let classic = "mark = \"logo\"\naccent = \"blue\"\n";
        let label = if theme == "dark" {
            "\x1b[0;38;2;104;112;132m"
        } else {
            "\x1b[0;38;2;126;132;149m"
        };
        let drawn =
            std::fs::read_to_string(design.join(format!("classic-logo-blue-{theme}.ansi")))?;
        let mut drawings = drawn.split("## ").skip(1);
        let mut columns = [
            format!("{label}El dibujo\x1b[0m\r\n\r\n"),
            format!("{label}nosh, en zsh\x1b[0m\r\n\r\n"),
        ];
        for situation in SITUATIONS {
            let boxed = situation.needs.iter().any(|n| n.0 == "container");
            let real = if boxed {
                in_container(situation.name, theme, classic)?
            } else {
                take(situation, theme, classic)?
            };
            let drawing: Vec<String> = if situation.name.is_empty() {
                session(theme)?
            } else {
                let block = drawings.next().unwrap_or_default();
                block.lines().skip(1).map(str::to_owned).collect()
            };
            let height = drawing.len().max(real.len());
            for (column, lines) in columns.iter_mut().zip([
                drawing,
                real.iter()
                    .map(|r| String::from_utf8_lossy(r).into_owned())
                    .collect(),
            ]) {
                column.push_str(&format!("{label}{}\x1b[0m\r\n", situation.name));
                for line in 0..height {
                    column.push_str(lines.get(line).map_or("", String::as_str));
                    column.push_str("\x1b[0m\r\n");
                }
                column.push_str("\r\n");
            }
            eprintln!("{theme}: {}", situation.name);
        }
        let screens = columns.map(|text| on_screen(&text));
        let scenes = screens.each_ref().map(|screen| Scene { screen, look });
        picture.beside(&scenes, &folder.join(format!("situaciones-{name}.png")))?;
    }
    Ok(())
}

/// The first block of the design's sheet, with the past of its session.
fn session(theme: &str) -> io::Result<Vec<String>> {
    let path = nosh_lab::repo().join(format!(
        "crates/nosh-prompt/tests/all/design/session-logo-blue-{theme}.ansi"
    ));
    let text = std::fs::read_to_string(path)?;
    Ok(text.lines().map(str::to_owned).collect())
}

fn columns() -> u16 {
    let own = std::env::var("NOSH_LAB_COLUMNS").ok();
    own.and_then(|n| n.parse().ok()).unwrap_or(COLUMNS)
}

fn on_screen(text: &str) -> vt100::Screen {
    let rows = u16::try_from(text.matches('\n').count() + 1).unwrap_or(u16::MAX);
    let mut parser = vt100::Parser::new(rows, columns(), 0);
    parser.process(b"\x1b[?25l");
    parser.process(text.as_bytes());
    parser.screen().clone()
}

/// `shot FILE THEME SETTINGS SCENE...`: some prompts in a picture, each one of
/// a shell of its own. A scene is one of the situations of the design by its
/// name, or what to do: commands and then what is left written, with `;;`
/// between them. `+` before a command: only the prompt after it is wanted.
/// `@` and some settings: the ones of the scenes after it, instead of the
/// first. `NOSH_LAB_COLUMNS`: how wide the terminal is.
pub fn shot(args: &[String]) -> io::Result<()> {
    let [file, theme, settings, scenes @ ..] = args else {
        return Err(io::Error::other("shot FILE THEME SETTINGS SCENE..."));
    };
    let look = if theme == "light" {
        Look::LIGHT
    } else {
        Look::DARK
    };
    let mut text = String::from("\x1b[?25l");
    let mut settings = settings.as_str();
    for (n, scene) in scenes.iter().enumerate() {
        if let Some(others) = scene.strip_prefix('@') {
            settings = others;
            continue;
        }
        let steps: Vec<&str> = scene.split(";;").map(str::trim).collect();
        let (typed, before) = steps.split_last().unwrap_or((&"", &[]));
        let own = Situation {
            name: "",
            before,
            text: typed,
            needs: &[],
        };
        let known = SITUATIONS.iter().find(|s| s.name == scene);
        if n > 0 {
            text.push_str("\r\n");
        }
        for row in take(known.unwrap_or(&own), theme, settings)? {
            text.push_str(&String::from_utf8_lossy(&row));
            text.push_str("\x1b[0m\r\n");
        }
    }
    let screen = on_screen(text.trim_end_matches("\r\n"));
    let scene = Scene {
        screen: &screen,
        look,
    };
    Picture::new(26.0)?.save(&[scene], Path::new(file))
}

/// A theme, its settings, and the terminal it is drawn in.
type Choice = (&'static str, &'static str, Look);

/// The other layouts, marks and accents, each in one real session.
pub fn choices(folder: &str) -> io::Result<()> {
    let folder = Path::new(folder);
    let picture = Picture::new(26.0)?;
    let sets: &[(&str, &[Choice])] = &[
        (
            "formas",
            &[
                ("dark", "", Look::DARK),
                ("dark", "layout = \"side\"\npast = \"dot\"\n", Look::DARK),
                ("dark", "layout = \"above\"\npast = \"time\"\n", Look::DARK),
                ("dark", "layout = \"below\"\npast = \"none\"\n", Look::DARK),
            ],
        ),
        (
            "marcas",
            &[
                ("dark", "mark = \"ghost\"\n", Look::DARK),
                ("dark", "mark = \"logo\"\n", Look::DARK),
                ("dark", "mark = \"none\"\n", Look::DARK),
                ("dark", "mark = \"ghost\"\naccent = \"blue\"\n", Look::DARK),
            ],
        ),
        (
            "formas-claro",
            &[
                ("light", "", Look::LIGHT),
                ("light", "layout = \"side\"\npast = \"dot\"\n", Look::LIGHT),
                (
                    "light",
                    "layout = \"above\"\npast = \"time\"\n",
                    Look::LIGHT,
                ),
                (
                    "light",
                    "layout = \"below\"\npast = \"none\"\n",
                    Look::LIGHT,
                ),
            ],
        ),
    ];
    let first = &SITUATIONS[0];
    for (name, all) in sets {
        let mut screens = Vec::new();
        for (theme, settings, look) in *all {
            let mut text = String::from("\x1b[?25l");
            for row in take(first, theme, settings)? {
                text.push_str(&String::from_utf8_lossy(&row));
                text.push_str("\x1b[0m\r\n");
            }
            screens.push((on_screen(text.trim_end_matches("\r\n")), *look));
        }
        let scenes: Vec<Scene<'_>> = screens
            .iter()
            .map(|(screen, look)| Scene {
                screen,
                look: *look,
            })
            .collect();
        picture.save(&scenes, &folder.join(format!("{name}.png")))?;
    }
    Ok(())
}
