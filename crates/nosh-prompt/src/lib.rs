//! nosh's own prompt.
//!
//! - [`facts`]: what there is to say, found out by [`folders`], [`git`] and
//!   [`tunnel`].
//! - [`piece`]: everything a prompt can say, a file for each.
//! - [`draw`](mod@draw): from the facts and the settings to the text, without
//!   asking anything. The configurator draws with it too, over [`scenes`].
//! - [`PromptService`]: the daemon's side. It answers at once with what is
//!   known, and sends the prompt again when something is known better.
//!
//! The shell's side is `zsh/lib/prompt.zsh`.

pub mod draw;
pub mod facts;
mod folders;
pub mod git;
pub mod piece;
pub mod scenes;
mod service;
pub mod text;
mod tunnel;

pub use draw::{Drawn, draw};
pub use facts::{Canvas, Facts};
pub use service::{PromptService, boxed, measure};

use nosh_config::{Depth, Mode, Store, Theme};
use std::collections::BTreeMap;
use std::process::ExitCode;

/// `nosh prompt [COLUMNS]`: the prompt in every made-up situation, with the
/// settings in force.
pub fn cli(args: &[String]) -> ExitCode {
    let columns = match args {
        [] => 80,
        [columns] if columns.parse::<usize>().is_ok_and(|c| c > 0) => columns.parse().unwrap_or(80),
        _ => {
            eprintln!("nosh prompt [COLUMNS]");
            return ExitCode::from(2);
        }
    };
    let mut variables = BTreeMap::new();
    for (name, value) in std::env::vars_os() {
        if let Some(key) = name.to_str().and_then(|n| n.strip_prefix("NOSH_")) {
            variables.insert(key.to_lowercase(), value.to_string_lossy().into_owned());
        }
    }
    let store = Store::new(nosh_config::path());
    let config = store.config_for(&variables);
    let system = std::env::var("COLORFGBG").ok();
    let system = system.and_then(|text| Mode::of_background(&text));
    let theme = Theme::new(
        &config,
        system.unwrap_or_else(|| store.system_mode()),
        Depth::True,
    );
    let canvas = Canvas {
        columns,
        ..Canvas::default()
    };
    for scene in scenes::scenes() {
        println!("{}\n", show(&scene, &config, &theme, &canvas));
    }
    ExitCode::SUCCESS
}

/// A situation as it is seen on the screen, with escape sequences.
pub fn show(
    scene: &scenes::Scene,
    config: &nosh_config::Config,
    theme: &Theme,
    canvas: &Canvas,
) -> String {
    let drawn = draw(&scene.facts, config, theme, canvas);
    let used = text::width(scene.command);
    let mut out = String::new();
    if let Some(above) = &drawn.above {
        out.push_str(&above.ansi(theme));
        out.push('\n');
    }
    out.push_str(&drawn.left.ansi(theme));
    out.push_str(scene.command);
    if let Some(right) = drawn.right_for(used, canvas) {
        let blank = canvas.columns - drawn.at() - used - right.width() - canvas.indent;
        out.push_str(&" ".repeat(blank));
        out.push_str(&right.ansi(theme));
    }
    if let Some(below) = &drawn.below {
        out.push('\n');
        out.push_str(&below.ansi(theme));
    }
    out
}
