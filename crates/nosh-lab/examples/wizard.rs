//! Pictures of the wizard in a real shell of 24 rows and 80 columns:
//! `cargo run -p nosh-lab --example wizard -- FOLDER [light]`
//!
//! It is the first terminal of somebody without settings, as a person would go
//! through it: with a Nerd Font, with the letters of ASCII, and with sixteen
//! colors. Then, the one of somebody who has settings.

use nosh_lab::{Home, Look, Picture, Scene, Shell};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

const FIRST: &str = "\
source $NOSH_LAB_PLUGIN
(( $+functions[_nosh_first] )) || source ${NOSH_LAB_PLUGIN:h}/lib/first.zsh
";

const LEFT: &str = "\x1b[D";
const RIGHT: &str = "\x1b[C";

/// The row to go to, the keys to press there, and the name of the picture, if
/// one is taken after them.
type Step = (&'static str, &'static str, &'static str);

const NEW: &[Step] = &[
    ("", "", "0-la-letra"),
    ("", "1", "1-en-reposo"),
    ("Rama de git", " ", ""),
    ("IP de la VPN", " ", "2-vpn-prendida"),
    ("IP de la VPN", LEFT, "3-vpn-a-la-izquierda"),
    ("Target", " ", ""),
    ("Separador", "|", "4-division"),
    ("Relleno", "\x1b[C\x1b[C", "5-lleno"),
    ("Renglones", RIGHT, "6-dos-renglones"),
    ("Relleno", "\x1b[D\x1b[D", ""),
    ("M\u{e1}s", " ", "7-todas"),
    ("", "bat", "8-busca"),
    ("", " \x1b", "9-de-vuelta"),
    ("Carpeta", "\r", "10-el-prompt"),
];

const LITTLE: &[Step] = &[
    ("IP de la VPN", " ", ""),
    ("IP de la VPN", LEFT, "1-vpn"),
    ("Separador", ">", "2-division"),
    ("Relleno", RIGHT, "3-suave"),
];

const OWN: &[Step] = &[("", "", "1-abre"), ("IP de la VPN", LEFT, "2-mueve")];

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let folder = PathBuf::from(args.first().map_or(".", String::as_str));
    std::fs::create_dir_all(&folder)?;
    let light = args.get(1).is_some_and(|a| a == "light");
    let (look, background) = if light {
        (Look::LIGHT, "rgb:fafa/fafa/fbfb")
    } else {
        (Look::DARK, "rgb:1616/1818/1d1d")
    };
    let picture = Picture::new(20.0)?;
    let mine = "mark = \"logo\"\naccent = \"blue\"\nleft = [\"machine\", \"dir\", \"vpn\", \"git\"]\nright = [\"result\", \"target\"]\n";
    for (name, settings, colors, font, steps) in [
        ("nuevo", None, "", "", NEW),
        ("ascii", None, "", "4", LITTLE),
        ("unicode-16", None, "16", "3", LITTLE),
        ("ascii-16", None, "16", "4", LITTLE),
        ("con-ajustes", Some(mine), "", "1", OWN),
    ] {
        let mut home = Home::empty()?;
        home.background = Some(background.to_owned());
        home.set("NOSH_COLORS", colors);
        match settings {
            Some(text) => {
                home.write(".config/nosh/config.toml", text)?;
                home.write(".zshrc", "source $NOSH_LAB_PLUGIN\n")?;
            }
            None => {
                home.write(".zshrc", FIRST)?;
                home.set("NOSH_FIRST", "1");
            }
        }
        let mut shell = Shell::sized(&home, 24, 80)?;
        shell.settle();
        if settings.is_some() {
            shell.type_text("$NOSH_BIN config --tui");
            shell.send(b"\r");
        }
        shell.until(5, |s| s.text().contains("esc"));
        shell.settle();
        shell.send(font.as_bytes());
        for (row, keys, file) in steps {
            shell.quiet(Duration::from_millis(80));
            to(&mut shell, row);
            shell.send(keys.as_bytes());
            shell.quiet(Duration::from_millis(150));
            if keys.ends_with('\r') {
                shell.settle();
            }
            if !file.is_empty() {
                take(
                    &shell,
                    &picture,
                    look,
                    &folder.join(format!("{name}-{file}.png")),
                )?;
            }
        }
    }
    Ok(())
}

/// Goes to a row by its name, down and then around from the first one.
fn to(shell: &mut Shell, name: &str) {
    for step in 0..60 {
        let here = |row: &str| row.starts_with(['▌', '|']) && row.contains(name);
        if name.is_empty() || shell.text().lines().any(here) {
            return;
        }
        shell.send(if step < 25 { b"\x1b[B" } else { b"\x1b[A" });
        shell.quiet(Duration::from_millis(20));
    }
}

fn take(shell: &Shell, picture: &Picture, look: Look, file: &Path) -> io::Result<()> {
    let screen = shell.screen().clone();
    let scene = Scene {
        screen: &screen,
        look,
    };
    picture.save(&[scene], file)
}
