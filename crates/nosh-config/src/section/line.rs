//! The command line: `commands`, and the tables of styles.

use super::{Reader, Section, set_name, set_texts};
use crate::Style;
use std::collections::BTreeMap;
use toml_edit::Table;

/// `commands = `
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Commands {
    /// A hue per role.
    #[default]
    Vivid,
    /// Two hues, mine and theirs; the rest by weight and lightness.
    Soft,
    /// `Vivid`, and what is theirs over a background.
    Marked,
    Off,
}

pub const COMMANDS: &[(&str, Commands)] = &[
    ("vivid", Commands::Vivid),
    ("soft", Commands::Soft),
    ("marked", Commands::Marked),
    ("off", Commands::Off),
];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Line {
    pub commands: Commands,
    /// `[styles]`: a style per kind (`ip = "accent bold"`), for any theme.
    pub styles: BTreeMap<String, String>,
    /// `[styles-dark]` and `[styles-light]`: only for that theme.
    pub dark: BTreeMap<String, String>,
    pub light: BTreeMap<String, String>,
}

impl Section for Line {
    fn read(keys: &mut Reader<'_>, last: &Self) -> Self {
        Self {
            commands: keys.name("commands", COMMANDS, last.commands),
            styles: keys.texts("styles", &last.styles, Style::valid),
            dark: keys.texts("styles-dark", &last.dark, Style::valid),
            light: keys.texts("styles-light", &last.light, Style::valid),
        }
    }

    fn write(&self, before: &Self, root: &mut Table) {
        set_name(root, "commands", COMMANDS, self.commands, before.commands);
        set_texts(root, "styles", &self.styles, &before.styles);
        set_texts(root, "styles-dark", &self.dark, &before.dark);
        set_texts(root, "styles-light", &self.light, &before.light);
    }
}
