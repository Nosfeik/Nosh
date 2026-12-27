//! Pictures of the wizard in a real shell, a step at a time:
//! `cargo run -p nosh-lab --example wizard -- FOLDER [light]`
//!
//! It is the first terminal of somebody without settings, three times: with a
//! Nerd Font, without one, and in a terminal that only has ASCII. The first
//! time goes through all of it as a person would, up to the prompt that was
//! chosen.

use nosh_lab::{Home, Look, Picture, Scene, Shell};
use std::io;
use std::path::{Path, PathBuf};

/// What is pressed in each step, by the beginning of its title. Everything
/// else is taken as it is.
const NERD: &[(&str, &str)] = &[
    ("¿Cuál", "1"),
    ("Forma", "5"),
    ("Marca", "2"),
    ("Piezas", "2"),
    ("Paleta", "1"),
    ("Acento", "4"),
    ("Pasado", "3"),
];
const UNICODE: &[(&str, &str)] = &[("¿Cuál", "Unicode"), ("Forma", "1")];
const ASCII: &[(&str, &str)] = &[("¿Cuál", "ASCII"), ("Forma", "3")];

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let folder = PathBuf::from(args.first().map_or(".", String::as_str));
    let light = args.get(1).is_some_and(|a| a == "light");
    let (look, background) = if light {
        (Look::LIGHT, "rgb:fafa/fafa/fbfb")
    } else {
        (Look::DARK, "rgb:1616/1818/1d1d")
    };
    let picture = Picture::new(20.0)?;
    let home = || -> io::Result<Home> {
        let mut home = Home::empty()?;
        home.write(".zshrc", FIRST)?;
        home.set("NOSH_FIRST", "1");
        home.background = Some(background.to_owned());
        Ok(home)
    };
    for (name, keys) in [("nerd", NERD), ("unicode", UNICODE), ("ascii", ASCII)] {
        let home = home()?;
        let mut shell = Shell::sized(&home, 24, 80)?;
        run(&mut shell, &picture, look, &folder, name, keys)?;
    }
    let home = home()?;
    pieces(&mut Shell::sized(&home, 24, 80)?, &picture, look, &folder)
}

/// The pieces one by one: as it opens, a group that is out, another one, and
/// one of its pieces put in.
fn pieces(shell: &mut Shell, picture: &Picture, look: Look, folder: &Path) -> io::Result<()> {
    const DOWN: &str = "\x1b[B";
    const RIGHT: &str = "\x1b[C";
    shell.settle();
    for _ in 0..10 {
        if shell.text().contains("Una por una") {
            break;
        }
        shell.send(b"\r");
        shell.settle();
    }
    let steps = [
        "5".to_owned(),
        DOWN.repeat(6),
        RIGHT.repeat(2),
        format!("{DOWN}{DOWN} "),
    ];
    for (n, keys) in steps.iter().enumerate() {
        shell.send(keys.as_bytes());
        shell.settle();
        let screen = shell.screen().clone();
        let scene = Scene {
            screen: &screen,
            look,
        };
        picture.save(&[scene], &folder.join(format!("una-por-una-{}.png", n + 1)))?;
    }
    Ok(())
}

const FIRST: &str = "\
source $NOSH_LAB_PLUGIN
(( $+functions[_nosh_first] )) || source ${NOSH_LAB_PLUGIN:h}/lib/first.zsh
";

fn run(
    shell: &mut Shell,
    picture: &Picture,
    look: Look,
    folder: &Path,
    name: &str,
    keys: &[(&str, &str)],
) -> io::Result<()> {
    for step in 1..40 {
        shell.settle();
        let text = shell.text();
        let title = text.lines().nth(2).unwrap_or_default().trim().to_owned();
        let over = !shell.screen().alternate_screen();
        let short: String = title
            .to_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(12)
            .collect();
        let short = if over { "prompt".to_owned() } else { short };
        let file = folder.join(format!("{name}-{step:02}-{short}.png"));
        let screen = shell.screen().clone();
        let scene = Scene {
            screen: &screen,
            look,
        };
        picture.save(&[scene], &file)?;
        if over {
            return Ok(());
        }
        let key = keys.iter().find(|k| title.starts_with(k.0)).map(|k| k.1);
        match key {
            // By its name: its number is the one before it.
            Some(name) if name.len() > 1 => {
                let row = text.lines().find(|l| l.contains(name)).unwrap_or_default();
                let number = row.trim_start_matches(['▌', '|', ' ']).chars().next();
                shell.send(number.unwrap_or('1').to_string().as_bytes());
            }
            Some(key) => shell.send(key.as_bytes()),
            None => shell.send(b"\r"),
        }
    }
    Ok(())
}
