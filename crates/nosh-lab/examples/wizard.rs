//! Pictures of the four steps of `nosh config --tui`, in a real shell:
//! `cargo run -p nosh-lab --example wizard -- FOLDER`

use nosh_lab::{Home, Look, Picture, Scene, Shell};
use std::io;
use std::path::Path;

const STEPS: &[(&str, &[&[u8]])] = &[
    ("asistente-1-forma", &[b"\r"]),
    ("asistente-2-pasado", &[b"\r"]),
    (
        "asistente-3-piezas",
        &[b"\x1b[B", b"\x1b[B", b"\x1b[B", b" ", b"\r"],
    ),
    ("asistente-4-color", &[b"\x1b[C", b"\x1b[C", b"\x1b[C"]),
];

fn main() -> io::Result<()> {
    let folder = std::env::args().nth(1).unwrap_or_else(|| ".".to_owned());
    let picture = Picture::new(20.0)?;
    let mut shots: Vec<Vec<vt100::Screen>> = vec![Vec::new(); STEPS.len()];
    for background in ["rgb:1616/1818/1d1d", "rgb:fafa/fafa/fbfb"] {
        let mut home = Home::empty()?;
        home.write(".zshrc", "source $NOSH_LAB_PLUGIN\n")?;
        home.background = Some(background.to_owned());
        let mut shell = Shell::sized(&home, 24, 80)?;
        shell.type_text("$NOSH_BIN config --tui");
        shell.enter();
        for (step, (_, keys)) in STEPS.iter().enumerate() {
            // The last key goes to the next step: before it, the picture.
            let last = step + 1 == STEPS.len();
            let before = if last { keys.len() } else { keys.len() - 1 };
            for key in &keys[..before] {
                shell.send(key);
                shell.settle();
            }
            shots[step].push(shell.screen().clone());
            for key in &keys[before..] {
                shell.send(key);
                shell.settle();
            }
        }
        shell.send(b"\x03");
        shell.settle();
    }
    for ((name, _), screens) in STEPS.iter().zip(&shots) {
        let looks = [Look::DARK, Look::LIGHT];
        let scenes: Vec<Scene<'_>> = screens
            .iter()
            .zip(looks)
            .map(|(screen, look)| Scene { screen, look })
            .collect();
        picture.save(&scenes, &Path::new(&folder).join(format!("{name}.png")))?;
    }
    Ok(())
}
