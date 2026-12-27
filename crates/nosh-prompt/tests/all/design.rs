//! `design/*.ansi` is what the design's own script draws for each situation
//! (`direcciones.py`, with the accent and the mark of the file's name). The
//! command itself is not compared here: its colors are the highlighter's.

use nosh_config::section::{Layout, Mark};
use nosh_config::{Accent, Config, Depth, Mode, Theme};
use nosh_prompt::scenes::{Scene, narrow, scenes};
use nosh_prompt::{Canvas, draw, show};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
struct Cell {
    letter: char,
    fg: String,
    bg: String,
    bold: bool,
}

/// Text with escape sequences, as cells. A blank has no color of its own.
fn cells(text: &str) -> Vec<Cell> {
    let mut cells = Vec::new();
    let mut now = Cell::default();
    let mut rest = text;
    while let Some(letter) = rest.chars().next() {
        if let Some(code) = rest.strip_prefix("\x1b[") {
            let (code, after) = code.split_once('m').unwrap();
            let parts: Vec<&str> = code.split(';').collect();
            let mut at = 0;
            while at < parts.len() {
                match parts[at] {
                    "0" => now = Cell::default(),
                    "1" => now.bold = true,
                    "38" => {
                        now.fg = parts[at + 2..at + 5].join(",");
                        at += 4;
                    }
                    "48" => {
                        now.bg = parts[at + 2..at + 5].join(",");
                        at += 4;
                    }
                    other => panic!("{other} in {code}"),
                }
                at += 1;
            }
            rest = after;
            continue;
        }
        let blank = Cell {
            letter,
            bg: now.bg.clone(),
            ..Cell::default()
        };
        cells.push(if letter == ' ' {
            blank
        } else {
            Cell {
                letter,
                ..now.clone()
            }
        });
        rest = &rest[letter.len_utf8()..];
    }
    while cells
        .last()
        .is_some_and(|c| c.letter == ' ' && c.bg.is_empty())
    {
        cells.pop();
    }
    cells
}

fn letters(cells: &[Cell]) -> String {
    cells.iter().map(|c| c.letter).collect()
}

fn compare(file: &str, config: &Config, mode: Mode, drawing: &str) {
    let theme = Theme::new(config, mode, Depth::True);
    let mut all: Vec<Scene> = scenes();
    all.push(narrow());
    let mut blocks = drawing.split("## ").skip(1);
    for scene in &all {
        let (name, lines) = blocks.next().unwrap().split_once('\n').unwrap();
        assert_eq!(name, scene.name);
        let canvas = Canvas {
            columns: if name == "46 columnas" { 46 } else { 80 },
            ..Canvas::default()
        };
        // A long command is cut in rows there.
        let whole = config.prompt.layout == Layout::Classic || config.prompt.layout == Layout::Side;
        let lines = lines.trim_end_matches('\n');
        let lines = if whole {
            lines.replace('\n', "")
        } else {
            lines.to_owned()
        };
        let mine = show(scene, config, &theme, &canvas);
        let at = draw(&scene.facts, config, &theme, &canvas).at();
        let command = at..at + scene.command.chars().count();
        assert_eq!(
            lines.lines().count(),
            mine.lines().count(),
            "{file}: {name}"
        );
        for (row, (want, got)) in lines.lines().zip(mine.lines()).enumerate() {
            let (mut want, mut got) = (cells(want), cells(got));
            assert_eq!(letters(&got), letters(&want), "{file}: {name}");
            let of_command = match config.prompt.layout {
                Layout::Above => row == 1,
                _ => row == 0,
            };
            if of_command {
                for cell in command.clone() {
                    want[cell] = Cell::default();
                    got[cell] = Cell::default();
                }
            }
            for (column, (want, got)) in want.iter().zip(&got).enumerate() {
                assert_eq!(got, want, "{file}: {name}, column {column}");
            }
        }
    }
}

fn config(layout: Layout, mark: Mark, accent: &str) -> Config {
    let mut config = Config::default();
    config.prompt.layout = layout;
    config.prompt.mark = mark;
    config.look.accent = Accent::parse(accent).unwrap();
    config
}

macro_rules! drawings {
    ($($test:ident: $file:literal, $layout:ident, $mark:ident, $accent:literal, $mode:ident;)*) => {$(
        #[test]
        fn $test() {
            compare(
                $file,
                &config(Layout::$layout, Mark::$mark, $accent),
                Mode::$mode,
                include_str!(concat!("design/", $file, ".ansi")),
            );
        }
    )*};
}

drawings! {
    classic: "classic-dark", Classic, Ghost, "nosbar", Dark;
    classic_in_light: "classic-light", Classic, Ghost, "nosbar", Light;
    his_choice: "classic-logo-blue-dark", Classic, Logo, "blue", Dark;
    his_choice_in_light: "classic-logo-blue-light", Classic, Logo, "blue", Light;
    the_logo_with_the_accent: "classic-logo-dark", Classic, Logo, "nosbar", Dark;
    without_a_mark: "classic-none-dark", Classic, None, "nosbar", Dark;
    side: "side-dark", Side, Ghost, "nosbar", Dark;
    side_in_light: "side-light", Side, Ghost, "nosbar", Light;
    above: "above-dark", Above, Ghost, "nosbar", Dark;
    above_in_light: "above-light", Above, Ghost, "nosbar", Light;
    below: "below-dark", Below, Ghost, "nosbar", Dark;
    below_in_light: "below-light", Below, Ghost, "nosbar", Light;
}
