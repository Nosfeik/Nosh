//! `palette = `: a color for each role, dark and light, with a name. It is the
//! only source of color of all that nosh draws, and of what it writes for
//! other tools.
//!
//! A palette says the few roles it wants; the rest is worked out from them as
//! always ([`Palette`](crate::Palette)). nosh's own says none, and so it is
//! the one there was before there were palettes. `accent`, `mine` and `error`
//! go over it.

use crate::describe::Choice;
use crate::palette::Token;
use crate::{Mode, Rgb};
use std::collections::BTreeMap;

/// The name of the one that says nothing.
pub(crate) const OWN: &str = "nosh";

/// The roles a palette can give a color to. The ones it does not say come from
/// these.
pub const ROLES: &[(&str, Token)] = &[
    ("accent", Token::Accent),
    ("theirs", Token::Theirs),
    ("mine", Token::Mine),
    ("error", Token::Error),
    ("text", Token::Text),
    ("soft", Token::Soft),
    ("dim", Token::Dim),
    ("faint", Token::Faint),
    ("frame", Token::Frame),
    ("box", Token::Box),
    ("command", Token::Command),
    ("runner", Token::Runner),
    ("option", Token::Option),
    ("string", Token::String),
    ("path", Token::Path),
    ("var", Token::Var),
    ("change", Token::Change),
];

/// A palette of nosh's.
struct Shipped {
    name: &'static str,
    /// The background it is for, dark and light.
    ground: (u32, u32),
    /// Each role in dark and in light, as they were published: the ones that
    /// cannot be read on a usual background are taken as far from it as it
    /// takes, keeping their hue.
    colors: &'static [(Token, u32, u32)],
}

/// nosh's own background, to work out contrasts only.
const GROUND: (u32, u32) = (0x16181d, 0xfafafb);

/// The first four are nosh's. The others are schemes with an owner: what is
/// here is their colors, as they publish them, given to nosh's roles. All of
/// them are under the MIT license, but for the light one of tokyonight:
///
/// - catppuccin, Mocha and Latte: <https://github.com/catppuccin/catppuccin>
/// - dracula, and Alucard: <https://github.com/dracula/dracula-theme>
/// - gruvbox: <https://github.com/morhetz/gruvbox>
/// - nord: <https://github.com/nordtheme/nord>
/// - tokyonight: Night, of
///   <https://github.com/enkia/tokyo-night-vscode-theme>, and Day, of
///   <https://github.com/folke/tokyonight.nvim> (Apache 2.0)
const SHIPPED: &[Shipped] = &[
    Shipped {
        name: OWN,
        ground: GROUND,
        colors: &[],
    },
    // Everything cold, and gold for the target.
    Shipped {
        name: "azules",
        ground: GROUND,
        colors: &[
            (Token::Accent, 0x60a5fa, 0x2f6fe0),
            (Token::Mine, 0x60a5fa, 0x2563cf),
            (Token::Box, 0x1e2b45, 0xe1eafa),
            (Token::Command, 0x60a5fa, 0x2563cf),
            (Token::Runner, 0x93c5fd, 0x0a6cba),
            (Token::Option, 0x22d3ee, 0x0e7490),
            (Token::String, 0xa3c4f3, 0x1e4a94),
            (Token::Path, 0xc7dcfc, 0x0c2f5e),
            (Token::Var, 0xa78bfa, 0x6d28d9),
            (Token::Change, 0xa3c4f3, 0x1e4a94),
        ],
    },
    // nosbar's: here the rose is mine, and what is theirs is cold.
    Shipped {
        name: "rosa",
        ground: GROUND,
        colors: &[
            (Token::Accent, 0x7dd3fc, 0x0369a1),
            (Token::Mine, 0xf75e7d, 0xd11f42),
            (Token::Error, 0xf2b036, 0x8b6001),
            (Token::Box, 0x33262c, 0xf7e6ea),
            (Token::Command, 0xf75e7d, 0xd11f42),
            (Token::Runner, 0xfda4b5, 0xa8324f),
            (Token::Option, 0xc4b5fd, 0x6d4bd8),
            (Token::String, 0xfbcfb8, 0x7a4a2f),
            (Token::Path, 0xf9a8d4, 0xa8327a),
            (Token::Var, 0x86dfa5, 0x1b7a3a),
            (Token::Change, 0xfda4b5, 0xa8324f),
        ],
    },
    // The green of an old screen, with amber for the target.
    Shipped {
        name: "fosforo",
        ground: GROUND,
        colors: &[
            (Token::Accent, 0xf2b84b, 0x8a5a00),
            (Token::Mine, 0x7bd88f, 0x1b7a3a),
            (Token::Error, 0xff7a6b, 0xb3362a),
            (Token::Text, 0xd3ead9, 0x17251b),
            (Token::Dim, 0x8aa892, 0x55695b),
            (Token::Box, 0x202b24, 0xe3efe6),
            (Token::Command, 0x7bd88f, 0x1b7a3a),
            (Token::Runner, 0xa9f0b8, 0x14562b),
            (Token::Option, 0x56d4dd, 0x0b6f80),
            (Token::String, 0xcdea84, 0x4a5a00),
            (Token::Path, 0xb9e8c4, 0x0d3b1c),
            (Token::Var, 0xa9c7ff, 0x3a5fb0),
            (Token::Change, 0xb9e8c4, 0x14562b),
        ],
    },
    Shipped {
        name: "catppuccin",
        ground: (0x1e1e2e, 0xeff1f5),
        colors: &[
            (Token::Accent, 0xfab387, 0xfe640b),
            (Token::Mine, 0x89b4fa, 0x1e66f5),
            (Token::Error, 0xf38ba8, 0xd20f39),
            (Token::Text, 0xcdd6f4, 0x4c4f69),
            (Token::Dim, 0xa6adc8, 0x6c6f85),
            (Token::Box, 0x313244, 0xe6e9ef),
            (Token::Command, 0x89b4fa, 0x1e66f5),
            (Token::Runner, 0xb4befe, 0x7287fd),
            (Token::Option, 0x89dceb, 0x04a5e5),
            (Token::String, 0xf5c2e7, 0xea76cb),
            (Token::Path, 0xa6e3a1, 0x40a02b),
            (Token::Var, 0xcba6f7, 0x8839ef),
            (Token::Change, 0xf9e2af, 0xdf8e1d),
        ],
    },
    Shipped {
        name: "dracula",
        ground: (0x282a36, 0xfffbeb),
        colors: &[
            (Token::Accent, 0xff79c6, 0xa3144d),
            (Token::Mine, 0xbd93f9, 0x644ac9),
            (Token::Error, 0xff5555, 0xcb3a2a),
            (Token::Text, 0xf8f8f2, 0x1f1f1f),
            (Token::Dim, 0x6272a4, 0x6c664b),
            (Token::Box, 0x343746, 0xece9df),
            (Token::Command, 0xbd93f9, 0x644ac9),
            (Token::Option, 0x8be9fd, 0x036a96),
            (Token::String, 0xf1fa8c, 0x846e15),
            (Token::Path, 0x50fa7b, 0x14710a),
            (Token::Var, 0xffb86c, 0xa34d14),
            (Token::Change, 0xf1fa8c, 0x846e15),
        ],
    },
    Shipped {
        name: "gruvbox",
        ground: (0x282828, 0xfbf1c7),
        colors: &[
            (Token::Accent, 0xfabd2f, 0xb57614),
            (Token::Mine, 0x458588, 0x076678),
            (Token::Error, 0xfb4934, 0x9d0006),
            (Token::Text, 0xebdbb2, 0x3c3836),
            (Token::Dim, 0xa89984, 0x7c6f64),
            (Token::Box, 0x3c3836, 0xebdbb2),
            (Token::Command, 0x458588, 0x076678),
            (Token::Option, 0xd3869b, 0x8f3f71),
            (Token::String, 0xd5c4a1, 0x665c54),
            (Token::Path, 0x8ec07c, 0x427b58),
            (Token::Var, 0xfe8019, 0xaf3a03),
            (Token::Change, 0xb8bb26, 0x79740e),
        ],
    },
    // It has no light one: these are its hues over its own white. And with so
    // little color, a few are lighter or darker to be told apart.
    Shipped {
        name: "nord",
        ground: (0x2e3440, 0xeceff4),
        colors: &[
            (Token::Accent, 0xb48ead, 0xb48ead),
            (Token::Mine, 0x5579b8, 0x345a92),
            (Token::Error, 0xc9505c, 0xb5404c),
            (Token::Text, 0xeceff4, 0x2e3440),
            (Token::Dim, 0x4c566a, 0x4c566a),
            (Token::Box, 0x3b4252, 0xd8dee9),
            (Token::Command, 0x5579b8, 0x345a92),
            (Token::Option, 0x8fbcbb, 0x8fbcbb),
            (Token::String, 0xd8dee9, 0x3b4252),
            (Token::Path, 0xebcb8b, 0x4c6a35),
            (Token::Var, 0xd08770, 0xd08770),
            (Token::Change, 0xa3be8c, 0xa3be8c),
        ],
    },
    Shipped {
        name: "tokyonight",
        ground: (0x1a1b26, 0xe1e2e7),
        colors: &[
            (Token::Accent, 0xff9e64, 0xb15c00),
            (Token::Mine, 0x7aa2f7, 0x2e7de9),
            (Token::Error, 0xf7768e, 0xf52a65),
            (Token::Text, 0xc0caf5, 0x343b58),
            (Token::Dim, 0x787c99, 0x6172b0),
            (Token::Box, 0x292e42, 0xd0d5e3),
            (Token::Command, 0x7aa2f7, 0x2e7de9),
            (Token::Option, 0x7dcfff, 0x007197),
            // Darker than Day's, to be told from its paths.
            (Token::String, 0x9ece6a, 0x3f5527),
            (Token::Path, 0x73daca, 0x118c74),
            (Token::Var, 0xbb9af7, 0x9854f1),
            (Token::Change, 0xe0af68, 0x8c6c3e),
        ],
    },
];

/// How the configurators call them, in the order they are offered.
pub const CHOICES: &[Choice] = &[
    Choice::new(OWN, ["nosh", "nosh"]),
    Choice::new("azules", ["Azules", "Blues"]),
    Choice::new("rosa", ["Rosa", "Rose"]),
    Choice::new("fosforo", ["Fósforo", "Phosphor"]),
    Choice::new("catppuccin", ["Catppuccin", "Catppuccin"]),
    Choice::new("dracula", ["Dracula", "Dracula"]),
    Choice::new("gruvbox", ["Gruvbox", "Gruvbox"]),
    Choice::new("nord", ["Nord", "Nord"]),
    Choice::new("tokyonight", ["Tokyo Night", "Tokyo Night"]),
];

pub fn names() -> impl Iterator<Item = &'static str> {
    SHIPPED.iter().map(|s| s.name)
}

/// Whether there is a palette with a name, of nosh's or of the file's.
pub(crate) fn exists(name: &str, own: &BTreeMap<String, String>) -> bool {
    let mine = |key: &String| key.split_once('.').is_some_and(|(n, _)| n == name);
    names().any(|n| n == name) || own.keys().any(mine)
}

/// The colors a palette says, for each theme.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scheme {
    dark: Vec<Said>,
    light: Vec<Said>,
    ground: (Rgb, Rgb),
}

/// The color a palette gives to a role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Said {
    pub token: Token,
    pub color: Rgb,
    /// Written in the file: it stays as it is, read or not.
    pub by_hand: bool,
}

impl Default for Scheme {
    fn default() -> Self {
        Self {
            dark: Vec::new(),
            light: Vec::new(),
            ground: (Rgb::from(GROUND.0), Rgb::from(GROUND.1)),
        }
    }
}

impl Scheme {
    /// `own`: the ones of the file, `NAME.dark.ROLE`.
    pub fn named(name: &str, own: &BTreeMap<String, String>) -> Self {
        let name = if name.is_empty() { OWN } else { name };
        let mut scheme = Self::default();
        if let Some(shipped) = SHIPPED.iter().find(|s| s.name == name) {
            scheme.ground = (Rgb::from(shipped.ground.0), Rgb::from(shipped.ground.1));
            let said = |token, color| Said {
                token,
                color: Rgb::from(color),
                by_hand: false,
            };
            for (token, dark, light) in shipped.colors {
                scheme.dark.push(said(*token, *dark));
                scheme.light.push(said(*token, *light));
            }
        }
        for (key, text) in own {
            let mut parts = key.splitn(3, '.');
            let (Some(of), Some(theme), Some(role)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let role = ROLES.iter().find(|r| r.0 == role);
            let (true, Some((_, token)), Some(color)) = (of == name, role, Rgb::parse(text)) else {
                continue;
            };
            let list = match theme {
                "dark" => &mut scheme.dark,
                "light" => &mut scheme.light,
                _ => continue,
            };
            list.retain(|c| c.token != *token);
            list.push(Said {
                token: *token,
                color,
                by_hand: true,
            });
        }
        scheme
    }

    /// Whether it has a color for a role in some theme.
    pub fn says(&self, token: Token) -> bool {
        self.dark
            .iter()
            .chain(&self.light)
            .any(|c| c.token == token)
    }

    pub(crate) fn of(&self, mode: Mode) -> &[Said] {
        match mode {
            Mode::Dark => &self.dark,
            Mode::Light => &self.light,
            // The terminal's own sixteen are its palette.
            Mode::Ansi => &[],
        }
    }

    /// The background it was made for. nosh never paints it: it is to work
    /// out contrasts, and for who draws a sample.
    pub fn ground(&self, mode: Mode) -> Rgb {
        match mode {
            Mode::Light => self.ground.1,
            _ => self.ground.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Color, Config, Depth, File, Theme};
    use std::path::Path;

    fn color(config: &Config, token: Token) -> String {
        let theme = Theme::new(config, Mode::Dark, Depth::True);
        match theme.palette.color(token) {
            Color::Rgb(rgb) => rgb.to_string(),
            other => format!("{other:?}"),
        }
    }

    fn config(text: &str) -> Config {
        let file = File::of(Path::new("/nowhere/config.toml"), text).unwrap();
        assert_eq!(file.problems(), []);
        file.config().clone()
    }

    #[test]
    fn a_palette_and_what_goes_over_it() {
        let own = config("");
        assert_eq!(config("palette = \"nosh\"\n"), own);
        let one = config("palette = \"fosforo\"\n");
        assert_eq!(color(&one, Token::Mine), "#7bd88f");
        assert_eq!(color(&one, Token::Accent), "#f2b84b");
        // What it does not say comes from what it says.
        assert_ne!(color(&one, Token::AccentDim), color(&own, Token::AccentDim));
        assert_ne!(color(&one, Token::Mine2), color(&own, Token::Mine2));
        let one = config("palette = \"azules\"\n");
        assert_eq!(color(&one, Token::Text), color(&own, Token::Text));
        // The keys there were before go over it.
        let one = config("palette = \"fosforo\"\naccent = \"blue\"\nmine = \"purple\"\n");
        let as_before = config("accent = \"blue\"\nmine = \"purple\"\n");
        for token in [Token::Accent, Token::Mine] {
            assert_eq!(color(&one, token), color(&as_before, token));
        }
    }

    #[test]
    fn one_of_your_own() {
        let text = "palette = \"noche\"\n[palettes.noche]\ndark.accent = \"#ff8800\"\ndark.box = \"#202020\"\n";
        let one = config(text);
        assert_eq!(color(&one, Token::Accent), "#ff8800");
        assert_eq!(color(&one, Token::Box), "#202020");
        let file = File::of(Path::new("/nowhere/x"), "palette = \"nadie\"\n").unwrap();
        assert_eq!(file.problems()[0].key, "palette");
    }
}
