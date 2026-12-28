//! `lsd` and `bat` for real, and what nosh draws of them, one beside the
//! other.

use crate::{Home, Look, Picture, Scene, Shell};
use nosh_config::{Config, Depth, File as Settings, Mode};
use nosh_tools::{FOLDER, INSIDE, JSON, Line, SCRIPT, Sample, Wear, What, Yours};
use std::ffi::CString;
use std::fs::{File, OpenOptions};
use std::io::{self, Error};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The folder of the samples, with its files: the sizes are of holes.
pub fn olmeca(home: &Home, now: i64) -> io::Result<()> {
    let root = home.path().join("olmeca");
    std::fs::create_dir_all(&root)?;
    for entry in FOLDER {
        let path = root.join(entry.name);
        match entry.what {
            What::Dir => std::fs::create_dir_all(&path)?,
            What::Link => {
                symlink(entry.to, &path)?;
                continue;
            }
            _ => {
                let text = if entry.name == SCRIPT.0 { SCRIPT.1 } else { "" };
                std::fs::write(&path, text)?;
                let file = OpenOptions::new().write(true).open(&path)?;
                if text.is_empty() {
                    file.set_len(entry.bytes)?;
                }
            }
        }
        std::fs::set_permissions(&path, PermissionsExt::from_mode(entry.mode))?;
    }
    for (folder, files) in INSIDE {
        for (name, _) in *files {
            File::create(root.join(folder).join(name))?;
        }
    }
    for (name, text) in [SCRIPT, JSON] {
        home.write(&format!("papeles/{name}"), text)?;
    }
    for entry in FOLDER {
        let path = CString::new(root.join(entry.name).as_os_str().as_bytes())?;
        let when = libc::timespec {
            tv_sec: now - entry.old,
            tv_nsec: 0,
        };
        // SAFETY: a name that ends in zero and two times. Of a link, its own.
        let done = unsafe {
            libc::utimensat(
                libc::AT_FDCWD,
                path.as_ptr(),
                [when, when].as_ptr(),
                libc::AT_SYMLINK_NOFOLLOW,
            )
        };
        if done != 0 {
            return Err(Error::last_os_error());
        }
    }
    Ok(())
}

pub fn now() -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |n| i64::try_from(n.as_secs()).unwrap_or(0))
}

/// A shell in that folder, once its tools are dressed.
pub fn dressed(home: &Home, rows: u16, columns: u16) -> io::Result<Shell> {
    let mut shell = Shell::sized(home, rows, columns)?;
    shell.run("cd ~/olmeca");
    for _ in 0..200 {
        // `bat` takes a while to make its themes.
        let done = shell.run("print -r -- \"[$_nosh_tools[bat]]\"");
        if done.contains("/bat-") {
            shell.run("clear");
            return Ok(shell);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(Error::other("the tools were not dressed"))
}

/// What nosh draws, on a screen of its own.
pub fn screen(lines: &[Line], depth: Depth, rows: u16, columns: u16) -> vt100::Parser {
    let mut parser = vt100::Parser::new(rows, columns, 0);
    let mut text = "\x1b[?25l".to_owned();
    for (at, line) in lines.iter().enumerate() {
        text.push_str(&format!("\x1b[{};1H", at + 1));
        for (style, piece) in line {
            text.push_str(&format!("{}{piece}", style.sgr(depth)));
        }
        text.push_str("\x1b[0m");
    }
    parser.process(text.as_bytes());
    parser
}

/// What the lab draws with: the settings of a file.
pub fn settings(text: &str) -> io::Result<Config> {
    let file = Settings::of(Path::new("config.toml"), text);
    let file = file.map_err(|problem| Error::other(problem.to_string()))?;
    match file.problems().first() {
        Some(problem) => Err(Error::other(problem.to_string())),
        None => Ok(file.config().clone()),
    }
}

/// The palettes of the pictures.
const PALETTES: &[(&str, &str)] = &[
    ("nosh", ""),
    ("azul", "accent = \"blue\"\n"),
    ("fosforo", "palette = \"fosforo\"\n"),
    ("morado", "accent = \"purple\"\nmine = \"teal\"\n"),
];

/// Pictures of the real ones at the left and nosh's drawings at the right.
/// `yours`: a folder with the settings you have for them, the ones of
/// [`YOURS`] that are there, to be seen as they are and with nosh's colors.
pub fn take(folder: &str, yours: Option<&str>) -> io::Result<()> {
    let picture = Picture::new(22.0)?;
    if let Some(yours) = yours {
        return before(folder, Path::new(yours), &picture);
    }
    for (mode, look) in [(Mode::Dark, Look::DARK), (Mode::Light, Look::LIGHT)] {
        for (name, set) in PALETTES {
            let text = format!("theme = \"{}\"\n{set}", mode.name());
            let config = settings(&text)?;
            let wear = Wear::new(&config, mode, Depth::True);
            let mut home = Home::plain()?;
            home.set("NOSH_TOOLS", "1");
            home.real(crate::HARMLESS)?;
            home.write(".config/nosh/config.toml", &text)?;
            let now = now();
            olmeca(&home, now)?;
            let mut shell = dressed(&home, 28, 78)?;
            shell.run("PS1=");
            let yours = Yours {
                user: shell.run("id -un").trim().to_owned(),
                ..Yours::default()
            };
            shell.run("clear; lsd -l; print; lsd --tree ../olmeca");
            let real = shell.screen().contents_formatted();
            shell.run("clear; cd ~/papeles; bat --paging=never puertos.sh salida.json");
            let mut left = vt100::Parser::new(28, 78, 0);
            left.process(&real);
            let draw = |sample: Sample| sample.draw(&wear, &config, &yours, 78, now);
            let mut lists = draw(Sample::List);
            lists.push(Line::new());
            lists.extend(draw(Sample::Tree));
            let mut files = draw(Sample::Script);
            files.extend(draw(Sample::Json));
            let lists = screen(&lists, Depth::True, 28, 78);
            let files = screen(&files, Depth::True, 28, 78);
            for (what, real, drawn) in [
                ("lista", left.screen(), &lists),
                ("archivo", shell.screen(), &files),
            ] {
                let scenes = [real, drawn.screen()].map(|screen| Scene { screen, look });
                let file = format!("{folder}/{what}-{name}-{}.png", mode.name());
                picture.beside(&scenes, Path::new(&file))?;
            }
        }
    }
    Ok(())
}

/// Folders of a home, as many have it.
const USUAL: &[&str] = &[
    "Desktop",
    "Dev",
    "Documents",
    "Downloads",
    "Finanzas",
    "Games",
    "go",
    "Hack",
    "Music",
    "Pictures",
    "Public",
    "Templates",
    "Trabajo",
    "Videos",
    "VMs",
    "Olmeca",
];

/// The folders with a drawing of their own, by what one does with them: some
/// have nosh's and some the one of `lsd`.
pub const GROUPS: &[(&str, &[&str])] = &[
    (
        "programar",
        &[
            ".cache",
            ".cargo",
            ".config",
            ".git",
            ".github",
            ".gnupg",
            ".local",
            ".rustup",
            ".ssh",
            ".venv",
            "backups",
            "bin",
            "build",
            "code",
            "dev",
            "dist",
            "docker",
            "docs",
            "fonts",
            "git",
            "go",
            "include",
            "iso",
            "lib",
            "logs",
            "node_modules",
            "projects",
            "python",
            "repos",
            "rust",
            "scripts",
            "server",
            "src",
            "target",
            "templates",
            "tests",
            "tmp",
            "tools",
            "vendor",
            "venv",
            "VMs",
        ],
    ),
    (
        "pentest",
        &[
            "AD",
            "android",
            "apk",
            "burp",
            "captures",
            "creds",
            "CTF",
            "engagements",
            "evidencias",
            "exploits",
            "hack",
            "hashes",
            "HTB",
            "linux",
            "loot",
            "malware",
            "mobile",
            "nmap",
            "payloads",
            "recon",
            "reportes",
            "scans",
            "SecLists",
            "shells",
            "targets",
            "THM",
            "vpn",
            "web",
            "windows",
            "wordlists",
        ],
    ),
    (
        "diario",
        &[
            "Capturas",
            "Descargas",
            "Documentos",
            "Escritorio",
            "Escuela",
            "Facturas",
            "Familia",
            "Finanzas",
            "Fondos",
            "Fotos",
            "Imágenes",
            "Juegos",
            "Libros",
            "Música",
            "Notas",
            "Personal",
            "Plantillas",
            "Proyectos",
            "Público",
            "Respaldos",
            "Salud",
            "Trabajo",
            "Viajes",
            "Vídeos",
        ],
    ),
];

/// Pictures of the folders of a home, listed by the real `lsd`; `other` is
/// a `nosh` built before a change, to see what it did at the left.
pub fn icons(folder: &str, other: Option<&str>) -> io::Result<()> {
    let picture = Picture::new(24.0)?;
    let groups: Vec<&str> = GROUPS.iter().map(|g| g.0).collect();
    for (mode, look) in [(Mode::Dark, Look::DARK), (Mode::Light, Look::LIGHT)] {
        let text = format!(
            "theme = \"{}\"\n[list.icons]\nOlmeca = \"loot\"\n",
            mode.name()
        );
        for (what, command, rows, columns) in [
            ("casa", "cd ~/casa; clear; lsd".to_owned(), 5, 72),
            (
                "grupos",
                format!("cd ~/grupos; clear; lsd -A {}", groups.join(" ")),
                24,
                76,
            ),
        ] {
            let mut shells = Vec::new();
            for nosh in other.map(Some).into_iter().chain([None]) {
                let mut home = Home::plain()?;
                home.set("NOSH_TOOLS", "1");
                if let Some(nosh) = nosh {
                    home.set("NOSH_BIN", nosh);
                }
                home.real(crate::HARMLESS)?;
                home.write(".config/nosh/config.toml", &text)?;
                olmeca(&home, now())?;
                let make = |place: String| std::fs::create_dir_all(home.path().join(place));
                for name in USUAL {
                    make(format!("casa/{name}"))?;
                }
                for (group, names) in GROUPS {
                    for name in *names {
                        make(format!("grupos/{group}/{name}"))?;
                    }
                }
                let mut shell = dressed(&home, rows, columns)?;
                shell.run("PS1=");
                shell.run(&command);
                shells.push((shell, home));
            }
            let scenes: Vec<Scene<'_>> = shells
                .iter()
                .map(|(shell, _)| Scene {
                    screen: shell.screen(),
                    look,
                })
                .collect();
            let file = format!("{folder}/{what}-{}.png", mode.name());
            picture.beside(&scenes, Path::new(&file))?;
        }
    }
    Ok(())
}

/// The home of who uses this, as far as `lsd` and `bat` go: `colors.zsh` is
/// what the `.zshrc` says of them.
const YOURS: &[&str] = &[
    ".config/lsd/config.yaml",
    ".config/lsd/colors.yaml",
    ".config/bat/config",
    ".config/nosh/config.toml",
    "colors.zsh",
];

fn before(folder: &str, yours: &Path, picture: &Picture) -> io::Result<()> {
    let home = Home::plain()?;
    home.real(crate::HARMLESS)?;
    home.write("colors.zsh", "")?;
    for name in YOURS {
        match std::fs::read_to_string(yours.join(name)) {
            Ok(text) => home.write(name, &text)?,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    home.write(
        ".zshrc",
        "source ~/colors.zsh\nPS1='> '\nNOSH_PROMPT=0\nsource $NOSH_LAB_PLUGIN\n",
    )?;
    olmeca(&home, now())?;
    for (what, command) in [
        ("lista", "lsd -l; print; lsd --tree ../olmeca"),
        (
            "archivo",
            "cd ~/papeles; bat --paging=never puertos.sh salida.json",
        ),
    ] {
        let mut shells = Vec::new();
        for on in ["0", "1"] {
            let mut shell = dressed(&home, 26, 64)?;
            shell.run(&format!("NOSH_TOOLS={on}"));
            shell.run("PS1=");
            shell.run(&format!("clear; {command}"));
            shells.push(shell);
        }
        let scenes: Vec<Scene<'_>> = shells
            .iter()
            .map(|shell| Scene {
                screen: shell.screen(),
                look: Look::DARK,
            })
            .collect();
        let file = format!("{folder}/antes-y-ahora-{what}.png");
        picture.beside(&scenes, Path::new(&file))?;
    }
    Ok(())
}
