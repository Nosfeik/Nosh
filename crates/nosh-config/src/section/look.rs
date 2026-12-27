//! What everything nosh draws has in common: `theme`, `accent`, `mine` and
//! `error`.

use super::{Reader, Section, set, set_name};
use crate::{Accent, ErrorHue, Mine, Mode};
use toml_edit::Table;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Look {
    /// `theme = "system" | "dark" | "light" | "ansi"`. `None` is `system`,
    /// the background of the terminal.
    pub theme: Option<Mode>,
    pub accent: Accent,
    pub mine: Mine,
    pub error: ErrorHue,
}

pub const MINE: &[(&str, Mine)] = &[
    ("auto", Mine::Auto),
    ("sky", Mine::Sky),
    ("teal", Mine::Teal),
    ("amber", Mine::Amber),
    ("purple", Mine::Purple),
];

pub const ERROR: &[(&str, ErrorHue)] = &[
    ("auto", ErrorHue::Auto),
    ("amber", ErrorHue::Amber),
    ("red", ErrorHue::Red),
    ("magenta", ErrorHue::Magenta),
];

impl Section for Look {
    fn read(keys: &mut Reader<'_>, last: &Self) -> Self {
        Self {
            theme: keys.get("theme", None, &last.theme, |v| Mode::setting(v.as_str()?)),
            accent: keys.get("accent", Accent::Nosbar, &last.accent, |v| {
                Accent::parse(v.as_str()?)
            }),
            mine: keys.name("mine", MINE, last.mine),
            error: keys.name("error", ERROR, last.error),
        }
    }

    fn write(&self, before: &Self, root: &mut Table) {
        if self.theme != before.theme {
            set(root, "theme", self.theme.map_or("system", Mode::name));
        }
        if self.accent != before.accent {
            set(root, "accent", self.accent.name());
        }
        set_name(root, "mine", MINE, self.mine, before.mine);
        set_name(root, "error", ERROR, self.error, before.error);
    }
}
