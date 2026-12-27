//! The four first layouts, byte by byte as they were when each one had its own
//! code: every situation, mark, width and kind of terminal, as zsh gets it.

use nosh_config::section::{Commands, Layout, Mark, Past, Piece};
use nosh_config::{Accent, Config, Depth, Mode, Theme};
use nosh_prompt::draw::rest;
use nosh_prompt::facts::Tunnel;
use nosh_prompt::scenes::{Scene, narrow, scenes};
use nosh_prompt::{Canvas, Facts, draw};
use std::fmt::Write;

/// The situations of the design, and what it does not draw.
fn all() -> Vec<Scene> {
    let mut all = scenes();
    all.push(narrow());
    let repo = narrow().facts.git;
    let more: Vec<Scene> = all
        .iter()
        .map(|scene| Scene {
            facts: Facts {
                failed: Some(130),
                took: Some(75),
                jobs: 5,
                git: repo.clone(),
                tunnel: match &scene.facts.tunnel {
                    Tunnel::Up(_) => Tunnel::Down("tun0".to_owned()),
                    other => other.clone(),
                },
                ..scene.facts.clone()
            },
            ..scene.clone()
        })
        .collect();
    all.extend(more);
    all
}

fn written(layout: Layout) -> String {
    let orders: [&[Piece]; 3] = [
        &Config::default().prompt.pieces,
        &[Piece::Target, Piece::Git, Piece::Dir],
        &[
            Piece::Vpn,
            Piece::Result,
            Piece::Dir,
            Piece::Machine,
            Piece::Target,
        ],
    ];
    let mut out = String::new();
    for scene in all() {
        for mark in [Mark::Ghost, Mark::Logo, Mark::None] {
            for (n, pieces) in orders.iter().enumerate() {
                for pictures in [true, false] {
                    let mut config = Config::default();
                    config.prompt.layout = layout;
                    config.prompt.mark = mark;
                    config.prompt.pieces = pieces.to_vec();
                    config.prompt.past = [Past::Arrow, Past::Dot, Past::Time][n];
                    if n == 1 {
                        config.look.accent = Accent::parse("mono").unwrap();
                    }
                    if n == 2 {
                        config.line.commands = Commands::Marked;
                    }
                    let depth = if pictures { Depth::True } else { Depth::Ansi8 };
                    let theme = Theme::new(&config, Mode::Dark, depth);
                    for columns in [10, 23, 24, 40, 59, 60, 80, 100, 160] {
                        let canvas = Canvas {
                            columns,
                            pictures,
                            ..Canvas::default()
                        };
                        let drawn = draw(&scene.facts, &config, &theme, &canvas);
                        let whole = [
                            drawn.above.as_ref(),
                            Some(&drawn.left),
                            drawn.below.as_ref(),
                            Some(&drawn.past),
                        ];
                        for text in whole.into_iter().flatten().chain(&drawn.right) {
                            let _ = writeln!(out, "{}|{}", text.width(), text.zsh(&theme, true));
                        }
                        let rest = rest(&scene.facts, &config, &theme, &canvas);
                        for text in rest.mark.iter().chain(&rest.arrow) {
                            let _ = writeln!(out, "{}", text.zsh(&theme, true));
                        }
                        for text in [&rest.dir, &rest.result] {
                            let _ = writeln!(out, "{}", text.zsh(&theme, true));
                        }
                    }
                }
            }
        }
    }
    out
}

/// FNV-1a.
fn mark_of(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[test]
fn the_first_layouts_draw_the_same_bytes() {
    let known = [
        (Layout::Classic, 12_631_429_936_936_927_204_u64),
        (Layout::Side, 3_639_512_913_302_890_687),
        (Layout::Above, 1_161_656_126_312_951_635),
        (Layout::Below, 16_134_662_808_892_154_718),
    ];
    let now = known.map(|(layout, _)| {
        let text = written(layout);
        // To see what changed: `NOSH_SAME=folder`, before and after.
        if let Some(folder) = std::env::var_os("NOSH_SAME") {
            let file = std::path::Path::new(&folder).join(format!("{layout:?}.txt"));
            std::fs::write(file, &text).unwrap();
        }
        (layout, mark_of(&text))
    });
    assert_eq!(now, known);
}
