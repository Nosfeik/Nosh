//! What everything nosh draws has in common: `palette`, `theme`, `accent`,
//! `mine`, `error` and `colors`.

use super::{Reader, Section, set, set_name, set_texts};
use crate::scheme::{self, Scheme};
use crate::{Accent, Depth, ErrorHue, Mine, Mode, Rgb};
use std::collections::BTreeMap;
use toml_edit::Table;

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Look {
    /// `palette = `: the name of one of nosh's or of one written in the file.
    /// The other keys go over it.
    pub palette: String,
    /// `[palettes.NAME]`: a color for each role, `dark.accent = "#..."`.
    pub palettes: BTreeMap<String, String>,
    /// `theme = "system" | "dark" | "light" | "ansi"`. `None` is `system`,
    /// the background of the terminal.
    pub theme: Option<Mode>,
    pub accent: Accent,
    pub mine: Mine,
    pub error: ErrorHue,
    /// `colors = 256`: how many the terminal shows. `None` is `auto`, what the
    /// shell found out.
    pub colors: Option<Depth>,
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

impl Look {
    /// The palette in force, or nosh's own if there is none with its name.
    pub fn scheme(&self) -> Scheme {
        Scheme::named(&self.palette, &self.palettes)
    }
}

const COLORS: &[(&str, Depth)] = &[
    ("24", Depth::True),
    ("256", Depth::Ansi256),
    ("16", Depth::Ansi16),
    ("8", Depth::Ansi8),
    ("0", Depth::None),
];

impl Section for Look {
    fn read(keys: &mut Reader<'_>, last: &Self) -> Self {
        let palettes = keys.texts("palettes", &last.palettes, |text| {
            Rgb::parse(text).is_some()
        });
        Self {
            palette: keys.get("palette", String::new(), &last.palette, |v| {
                match v.as_str()? {
                    scheme::OWN => Some(String::new()),
                    name => scheme::exists(name, &palettes).then(|| name.to_owned()),
                }
            }),
            palettes,
            theme: keys.get("theme", None, &last.theme, |v| Mode::setting(v.as_str()?)),
            accent: keys.get("accent", Accent::Nosbar, &last.accent, |v| {
                Accent::parse(v.as_str()?)
            }),
            mine: keys.name("mine", MINE, last.mine),
            error: keys.name("error", ERROR, last.error),
            colors: keys.get("colors", None, &last.colors, |v| {
                let number = v.as_integer().map(|n| n.to_string());
                let text = number.as_deref().or_else(|| v.as_str())?;
                if text == "auto" {
                    return Some(None);
                }
                COLORS.iter().find(|c| c.0 == text).map(|c| Some(c.1))
            }),
        }
    }

    fn write(&self, before: &Self, root: &mut Table) {
        if self.palette != before.palette {
            let own = self.palette.is_empty();
            set(
                root,
                "palette",
                if own { scheme::OWN } else { &self.palette },
            );
        }
        set_texts(root, "palettes", &self.palettes, &before.palettes);
        if self.theme != before.theme {
            set(root, "theme", self.theme.map_or("system", Mode::name));
        }
        if self.accent != before.accent {
            set(root, "accent", self.accent.name());
        }
        set_name(root, "mine", MINE, self.mine, before.mine);
        set_name(root, "error", ERROR, self.error, before.error);
        if self.colors != before.colors {
            let name = COLORS.iter().find(|c| Some(c.1) == self.colors);
            match name.and_then(|c| c.0.parse::<i64>().ok()) {
                Some(number) => set(root, "colors", number),
                None => set(root, "colors", "auto"),
            }
        }
    }
}
