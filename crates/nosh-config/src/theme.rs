//! The style of each kind of thing in a command line.

use crate::section::Commands;
use crate::{Color, Config, Depth, Mode, Palette, Style, Token};
use std::collections::HashMap;

/// A kind of thing nosh tells apart, and how it looks unless told otherwise.
///
/// Kinds go from the general to the particular with dots: a kind without a
/// style of its own has its parent's (`hash.md5`, then `hash`).
#[derive(Debug, Clone, Copy)]
pub struct KindInfo {
    pub name: &'static str,
    pub style: &'static str,
    /// With `commands = "soft"`.
    pub soft: &'static str,
    /// It belongs to the target. With `commands = "marked"`, it is over a
    /// background.
    pub theirs: bool,
}

impl KindInfo {
    const fn soft(self, soft: &'static str) -> Self {
        Self { soft, ..self }
    }
}

const fn kind(name: &'static str, style: &'static str) -> KindInfo {
    KindInfo {
        name,
        style,
        soft: style,
        theirs: false,
    }
}

const fn theirs(name: &'static str, style: &'static str) -> KindInfo {
    KindInfo {
        name,
        style,
        soft: style,
        theirs: true,
    }
}

/// Every kind with its own style, and the one it has with `commands = "soft"`
/// where it is another (blue is mine, the accent is
/// theirs, and nothing else has a hue).
///
/// Each role has a hue: commands, options, paths, strings, variables and
/// numbers. What is theirs stands out from all of them, and weight and
/// lightness say the rest. Only the target and the holes of a template have a
/// background, and **an underline always says "look here"**.
///
/// To add one, add its line here, and paint it from a classifier.
pub const KINDS: &[KindInfo] = &[
    // What runs.
    kind("command", "command bold").soft("text bold"),
    kind("command.builtin", "command bold").soft("soft bold"),
    kind("command.alias", "command bold").soft("mine bold"),
    kind("command.function", "command bold").soft("mine bold"),
    // Not a command yet, but still being written.
    kind("command.partial", "dim"),
    kind("command.unknown", "error underline"),
    // `dir` in `gobuster dir`.
    kind("subcommand", "command").soft("text"),
    kind("subcommand.unknown", "error underline"),
    // `sudo`, `proxychains4`: they run another.
    kind("prefix", "runner bold").soft("soft bold"),
    // The `root` of `sudo -u root`.
    kind("prefix.value", "text"),
    kind("reserved", "runner bold").soft("soft bold"),
    kind("function", "command bold").soft("mine bold"),
    // The shell's own signs.
    kind("separator", "soft bold").soft("dim bold"),
    kind("redirect", "soft bold").soft("dim bold"),
    kind("comment", "faint"),
    kind("stray", "error bold underline"),
    kind("assign", "var").soft("mine"),
    kind("assign.sign", "soft").soft("dim bold"),
    kind("glob", "var bold").soft("soft bold"),
    kind("brace", "var bold").soft("soft bold"),
    kind("tilde", "path").soft("mine"),
    kind("history", "var bold").soft("soft bold"),
    kind("subst", "soft bold").soft("dim bold"),
    kind("arith", "var").soft("soft"),
    kind("heredoc", "string").soft("soft"),
    kind("heredoc.tag", "dim bold"),
    // Quotes and variables.
    kind("string", "string").soft("soft"),
    kind("string.quote", "string").soft("dim"),
    kind("string.unclosed", "error bold underline"),
    kind("escape", "var").soft("dim"),
    kind("var", "var").soft("mine"),
    kind("var.mine", "mine bold"),
    theirs("var.target", "theirs bold"),
    // `$PASSWORD`: its name is no secret, and the settings can say otherwise.
    kind("var.secret", "var").soft("mine"),
    kind("var.unset", "error underline"),
    // Arguments.
    kind("option", "option").soft("dim"),
    kind("option.unknown", "error underline"),
    // It needs a value, and the command ended.
    kind("option.unfinished", "error underline"),
    // Not one of the few the option takes.
    kind("value.unknown", "error underline"),
    kind("number", "var").soft("text"),
    kind("number.unit", "dim"),
    kind("date", "text"),
    // Long and opaque: nobody reads them, but they are no secret.
    kind("uuid", "string").soft("soft"),
    kind("hex", "string").soft("soft"),
    kind("base64", "string").soft("soft"),
    // `LHOST=` among the arguments, a key of a JSON body.
    kind("key", "dim"),
    kind("path", "path").soft("mine"),
    // The folders of a long path, and the name of a wordlist.
    kind("path.folder", "path2").soft("mine2"),
    kind("path.wordlist", "path bold").soft("mine bold"),
    kind("path.partial", "dim"),
    kind("path.new", "text"),
    // It exists and `>` is about to erase it.
    kind("path.over", "path underline").soft("mine underline"),
    kind("path.missing", "error underline"),
    // What a pentester looks for.
    // The current target, written by hand.
    theirs("target", "theirs-strong bold bg=theirs-dim"),
    theirs("ip", "theirs bold"),
    theirs("ip.mask", "theirs"),
    kind("ip.mine", "mine bold"),
    kind("ip.bad", "error underline"),
    theirs("domain", "theirs bold"),
    // Not among the targets of the engagement.
    theirs("outside", "theirs bold underline"),
    theirs("port", "theirs"),
    // The `:` before it, and the commas and dashes of a list.
    theirs("port.sign", "theirs"),
    kind("port.mine", "mine"),
    kind("port.bad", "error underline"),
    theirs("mac", "theirs"),
    // An Android package: the app that is being tested.
    theirs("package", "theirs bold"),
    kind("interface", "mine"),
    kind("url.scheme", "dim"),
    kind("url.path", "text"),
    kind("url.key", "dim"),
    kind("url.value", "text"),
    kind("url.sign", "dim"),
    kind("url.fragment", "text"),
    theirs("user", "theirs"),
    // The `/` and the `@` around a user.
    kind("user.sign", "text"),
    kind("secret", "faint"),
    kind("header", "string").soft("soft"),
    // `FUZZ`, and the holes of a template.
    kind("placeholder", "text bold bg=box"),
    kind("hash", "faint"),
    // The part that says what hash it is.
    kind("hash.type", "soft bold"),
    kind("hash.nt", "string").soft("soft"),
];

#[derive(Debug, Clone)]
pub struct Theme {
    pub palette: Palette,
    pub depth: Depth,
    styles: HashMap<String, Style>,
}

impl Theme {
    /// Settles the styles: nosh's own, the settings' for any theme, and the
    /// settings' for this one. `system` is the theme of the terminal, for
    /// who has not asked for another, and `depth` the colors it has.
    pub fn new(config: &Config, system: Mode, depth: Depth) -> Self {
        let look = &config.look;
        let depth = look.colors.unwrap_or(depth);
        let mode = look.theme.unwrap_or(system);
        let palette = Palette::with(mode, look);
        // With so few colors, the hues of the palette would fall on the same
        // ones: the line has the terminal's own instead, one per role.
        let few = mode == Mode::Ansi || matches!(depth, Depth::Ansi8 | Depth::Ansi16);
        let line = if few {
            Palette::new(Mode::Ansi, look.accent, look.mine, look.error)
        } else {
            palette.clone()
        };
        let commands = config.line.commands;
        let own = KINDS.iter().filter_map(|kind| {
            let text = match commands {
                Commands::Soft => kind.soft,
                _ => kind.style,
            };
            let mut style = Style::parse(text, &line)?;
            if commands == Commands::Marked && kind.theirs {
                // The target keeps the accent, to be told from the others.
                let mark = match kind.name {
                    "target" => Style::parse("accent-strong bg=accent-dim", &line)?,
                    _ => Style::parse("text bg=accent-dim", &line)?,
                };
                (style.fg, style.bg) = (mark.fg, mark.bg);
            }
            if few && style.bg != Color::Default {
                // None of the sixteen is a background that can be read on in
                // every terminal; its own, the other way round, always is.
                (style.bg, style.standout) = (Color::Default, true);
            }
            Some((kind.name.to_owned(), style))
        });
        let mine = match mode {
            Mode::Dark => Some(&config.line.dark),
            Mode::Light => Some(&config.line.light),
            Mode::Ansi => None,
        };
        let set = config
            .line
            .styles
            .iter()
            .chain(mine.into_iter().flatten())
            .filter_map(|(k, v)| Some((k.clone(), Style::parse(v, &palette)?)));
        let styles = own.chain(set).collect();
        Self {
            palette,
            depth,
            styles,
        }
    }

    /// The style of a kind, or of the closest parent that has one.
    pub fn style(&self, kind: &str) -> Style {
        let mut name = kind;
        loop {
            if let Some(style) = self.styles.get(name) {
                return *style;
            }
            match name.rfind('.') {
                Some(dot) => name = &name[..dot],
                None => return Style::default(),
            }
        }
    }

    /// The style as `region_highlight` wants it.
    pub fn zsh(&self, kind: &str) -> String {
        self.style(kind).zsh(self.depth)
    }

    /// Whether a kind looks like any other word: the color of the letters and
    /// nothing else. Those are the terminal's own, and painting them only
    /// costs.
    pub fn is_plain(&self, kind: &str) -> bool {
        let plain = Style {
            fg: self.palette.color(Token::Text),
            ..Style::default()
        };
        let style = self.style(kind);
        style == plain || style == Style::default()
    }

    /// The style as an escape sequence.
    pub fn sgr(&self, kind: &str) -> String {
        self.style(kind).sgr(self.depth)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::distance;
    use crate::{Accent, Rgb};

    #[test]
    fn every_default_is_a_style() {
        for kind in KINDS {
            assert!(Style::valid(kind.style), "{}", kind.name);
            assert!(Style::valid(kind.soft), "{}", kind.name);
        }
        let mut names: Vec<_> = KINDS.iter().map(|k| k.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), KINDS.len(), "a kind is twice in the list");
    }

    #[test]
    fn an_underline_only_calls_for_attention() {
        for kind in KINDS {
            for style in [kind.style, kind.soft] {
                let lined = style.contains("underline");
                let warns = style.contains("error") || matches!(kind.name, "path.over" | "outside");
                assert_eq!(lined, warns, "{}", kind.name);
            }
        }
    }

    #[test]
    fn the_settings_win_and_the_theme_s_own_win_more() {
        let mut config = Config::default();
        config.look.accent = Accent::Color(Rgb::from(0xff8800));
        let set = |k: &str, v: &str| (k.to_owned(), v.to_owned());
        config.line.styles = [
            set("port", "2"),
            set("mac", "accent"),
            set("hash", "nonsense"),
        ]
        .into();
        config.line.light = [set("port", "3")].into();
        let dark = Theme::new(&config, Mode::Dark, Depth::True);
        assert_eq!(dark.zsh("ip"), "fg=#ff8800,bold");
        assert_eq!(dark.zsh("mac"), "fg=#ff8800");
        assert_eq!(dark.zsh("port"), "fg=2");
        let light = Theme::new(&config, Mode::Light, Depth::True);
        assert_eq!(light.zsh("port"), "fg=3");
        assert_eq!(
            light.zsh("hash"),
            light.zsh("secret"),
            "a wrong style is ignored"
        );
    }

    #[test]
    fn a_kind_without_style_has_its_parents() {
        let theme = Theme::new(&Config::default(), Mode::Dark, Depth::True);
        assert_eq!(theme.zsh("hash.sha256"), theme.zsh("hash"));
        assert_ne!(theme.zsh("hash.nt"), theme.zsh("hash"));
        assert_eq!(theme.zsh("nothing.like.this"), "none");
    }

    /// nosbar's, and some written by hand: a light blue, a loud yellow, and
    /// two that are too dark or too light to be read as they are.
    const ACCENTS: &[&str] = &[
        "nosbar",
        "wallpaper",
        "mono",
        "blue",
        "teal",
        "green",
        "yellow",
        "orange",
        "red",
        "pink",
        "purple",
        "slate",
        "#7dd3fc",
        "#d4ff00",
        "#8b0000",
        "#1d2f6f",
        "#00ff88",
        "#ffd6e8",
    ];

    fn with(accent: &str) -> Config {
        let mut config = Config::default();
        config.look.accent = Accent::parse(accent).unwrap();
        config
    }

    fn rgb(color: Color) -> Rgb {
        match color {
            Color::Rgb(rgb) => rgb,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn theirs_mine_options_and_errors_are_told_apart_with_any_accent() {
        const MINES: &[crate::Mine] = &[
            crate::Mine::Auto,
            crate::Mine::Sky,
            crate::Mine::Teal,
            crate::Mine::Amber,
            crate::Mine::Purple,
        ];
        let kinds = ["ip", "command", "ip.mine", "option", "option.unknown"];
        for mode in [Mode::Dark, Mode::Light] {
            for (accent, mine) in ACCENTS
                .iter()
                .flat_map(|a| MINES.iter().map(move |m| (*a, *m)))
            {
                let mut config = with(accent);
                config.look.mine = mine;
                let theme = Theme::new(&config, mode, Depth::True);
                // A hue for mine is a choice, and can come close to the accent.
                let least = if mine == crate::Mine::Auto {
                    0.095
                } else {
                    0.08
                };
                for (at, a) in kinds.iter().enumerate() {
                    for b in &kinds[at + 1..] {
                        let (one, other) = (theme.style(a), theme.style(b));
                        // Blue is what is mine and what runs, on purpose.
                        // With mine in amber and a red accent no color is left
                        // for it but that line.
                        let same = match (*a, *b) {
                            ("command", "ip.mine") => true,
                            ("ip.mine", "option.unknown") => mine == crate::Mine::Amber,
                            _ => false,
                        };
                        let got = distance(rgb(one.fg), rgb(other.fg));
                        assert!(
                            same || got >= least,
                            "{a} and {b} with {accent} and {mine:?} in {mode:?}: {got:.3}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn no_two_roles_look_the_same() {
        let roles = ["ip", "command", "option", "path", "var", "string"];
        for mode in [Mode::Dark, Mode::Light] {
            for accent in ACCENTS {
                let theme = Theme::new(&with(accent), mode, Depth::True);
                for (at, a) in roles.iter().enumerate() {
                    for b in &roles[at + 1..] {
                        let got = distance(rgb(theme.style(a).fg), rgb(theme.style(b).fg));
                        assert!(
                            got >= 0.08,
                            "{a} and {b} with {accent} in {mode:?}: {got:.3}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn every_color_can_be_read() {
        const DARK: &[u32] = &[0x0f1115, 0x16181d, 0x1e1e2e, 0x000000];
        const LIGHT: &[u32] = &[0xfafafb, 0xffffff];
        for (mode, backgrounds) in [(Mode::Dark, DARK), (Mode::Light, LIGHT)] {
            for accent in ACCENTS {
                let theme = Theme::new(&with(accent), mode, Depth::True);
                for kind in KINDS {
                    let style = theme.style(kind.name);
                    let least = if kind.style == "faint" { 3.0 } else { 4.5 };
                    for background in backgrounds {
                        let on = match style.bg {
                            Color::Default => Rgb::from(*background),
                            bg => rgb(bg),
                        };
                        let got = rgb(style.fg).contrast(on);
                        assert!(
                            got >= least,
                            "{} with {accent} in {mode:?} on {on}: {got:.2}",
                            kind.name
                        );
                    }
                }
            }
        }
    }

    /// Every palette with a name, alone and with an accent of the settings.
    fn palettes() -> Vec<(String, Config)> {
        let mut all = Vec::new();
        for palette in crate::scheme::names().skip(1) {
            for accent in ["nosbar", "blue", "green", "orange", "red", "purple", "mono"] {
                let mut config = with(accent);
                config.look.palette = palette.to_owned();
                all.push((format!("{palette} with {accent}"), config));
            }
        }
        all
    }

    #[test]
    fn every_palette_can_be_read_and_its_roles_told_apart() {
        const DARK: &[u32] = &[0x0f1115, 0x16181d, 0x1e1e2e, 0x000000];
        const LIGHT: &[u32] = &[0xfafafb, 0xffffff];
        let mut wrong = Vec::new();
        for (name, config) in palettes() {
            for (mode, backgrounds) in [(Mode::Dark, DARK), (Mode::Light, LIGHT)] {
                let theme = Theme::new(&config, mode, Depth::True);
                let ground = theme.palette.ground.unwrap();
                let grounds: Vec<Rgb> = backgrounds.iter().map(|b| Rgb::from(*b)).collect();
                for kind in KINDS {
                    let style = theme.style(kind.name);
                    let least = if kind.style == "faint" { 3.0 } else { 4.5 };
                    for on in grounds.iter().chain([&ground]) {
                        let on = match style.bg {
                            Color::Default => *on,
                            bg => rgb(bg),
                        };
                        let got = rgb(style.fg).contrast(on);
                        if got < least {
                            let kind = kind.name;
                            wrong.push(format!("{name} {mode:?}: {kind} on {on}: {got:.2}"));
                        }
                    }
                }
                // In a piece with a quiet background.
                let on = rgb(theme.palette.color(Token::Box));
                for (token, what) in [
                    (Token::Text, "text"),
                    (Token::Mine, "mine"),
                    (Token::Anchor, "anchor"),
                    (Token::Dim, "dim"),
                    (Token::Short, "short"),
                    (Token::Change, "change"),
                    (Token::Var, "var"),
                ] {
                    let got = rgb(theme.palette.color(token)).contrast(on);
                    if got < 4.0 {
                        wrong.push(format!("{name} {mode:?}: {what} on box {on}: {got:.2}"));
                    }
                }
                let mut far = |a: &str, b: &str, least: f64| {
                    let got = distance(rgb(theme.style(a).fg), rgb(theme.style(b).fg));
                    if got < least {
                        wrong.push(format!("{name} {mode:?}: {a} and {b}: {got:.3}"));
                    }
                };
                let roles = ["ip", "command", "option", "path", "var", "string"];
                for (at, a) in roles.iter().enumerate() {
                    for b in &roles[at + 1..] {
                        far(a, b, 0.08);
                    }
                }
                for (a, b) in [
                    ("ip", "command"),
                    ("ip", "ip.mine"),
                    ("ip", "option.unknown"),
                    ("command", "option"),
                    ("command", "option.unknown"),
                    ("option", "option.unknown"),
                ] {
                    // An accent by hand can take the place of an error's hue.
                    let own = name.ends_with("nosbar");
                    far(a, b, if own { 0.095 } else { 0.09 });
                }
                let few = Theme::new(&config, mode, Depth::Ansi256);
                let seen = roles.map(|kind| few.style(kind).fg.at(Depth::Ansi256));
                for (at, color) in seen.iter().enumerate() {
                    if seen[at + 1..].contains(color) {
                        let role = roles[at];
                        wrong.push(format!("{name} {mode:?} in 256: {role} twice"));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn an_accent_as_blue_as_the_commands_is_not_theirs() {
        let ip = |accent: &str| Theme::new(&with(accent), Mode::Dark, Depth::True).zsh("ip");
        assert_eq!(ip("nosbar"), "fg=#f75e7d,bold");
        assert_eq!(ip("teal"), "fg=#3fd0bd,bold");
        let gold = ip("blue");
        assert_eq!(gold, "fg=#fab550,bold", "a color, and no background");
        for accent in ["mono", "slate", "purple", "#7dd3fc", "#1d2f6f"] {
            assert_eq!(ip(accent), gold, "{accent}");
        }
    }

    #[test]
    fn only_who_asks_for_marks_gets_them() {
        let mut config = Config::default();
        let of = |c: &Config, kind: &str| Theme::new(c, Mode::Dark, Depth::True).zsh(kind);
        for accent in ACCENTS {
            let config = with(accent);
            for kind in KINDS.iter().filter(|k| !k.style.contains("bg=")) {
                let style = of(&config, kind.name);
                assert!(!style.contains("bg="), "{} with {accent}", kind.name);
            }
        }
        // The second `-` of `-p-` is every port, and looks like one.
        assert_eq!(of(&config, "port.sign"), of(&config, "port"));
        config.line.commands = Commands::Marked;
        assert_eq!(of(&config, "ip"), "fg=#dce2ec,bg=#482732,bold");
        assert_eq!(of(&config, "command"), "fg=#60a5fa,bold");
        config.look.accent = Accent::Named("blue");
        assert_eq!(of(&config, "ip"), "fg=#dce2ec,bg=#26374e,bold");
    }

    #[test]
    fn soft_is_the_look_with_two_hues() {
        let mut config = Config::default();
        config.line.commands = Commands::Soft;
        let of = |c: &Config, kind: &str| Theme::new(c, Mode::Dark, Depth::True).zsh(kind);
        for (kind, want) in [
            ("command", "fg=#dce2ec,bold"),
            ("option", "fg=#8f99b5"),
            ("path", "fg=#60a5fa"),
            ("string", "fg=#b4bcd0"),
            ("ip", "fg=#f75e7d,bold"),
        ] {
            assert_eq!(of(&config, kind), want, "{kind}");
        }
        config.look.accent = Accent::Named("blue");
        assert_eq!(of(&config, "ip"), "fg=#fab550,bold");
    }

    #[test]
    fn fewer_colors_still_tell_the_roles_apart() {
        let roles = ["ip", "command", "option", "option.unknown", "path", "var"];
        let all = |mode, depth, accent: &str| {
            let theme = Theme::new(&with(accent), mode, depth);
            roles.map(|kind| theme.style(kind).fg.at(depth))
        };
        for accent in ACCENTS {
            for (mode, depth) in [
                (Mode::Dark, Depth::Ansi256),
                (Mode::Light, Depth::Ansi256),
                (Mode::Dark, Depth::Ansi16),
                (Mode::Light, Depth::Ansi8),
                (Mode::Ansi, Depth::True),
            ] {
                let seen = all(mode, depth, accent);
                for (at, color) in seen.iter().enumerate() {
                    let twice = seen[at + 1..].contains(color);
                    assert!(!twice, "{accent} in {mode:?} at {depth:?}: {seen:?}");
                }
            }
        }
        let theme = Theme::new(&with("blue"), Mode::Dark, Depth::Ansi16);
        assert_eq!(theme.zsh("command"), "fg=4,bold");
        assert_eq!(theme.zsh("option"), "fg=6");
        // No gray of the terminal can be read on for sure.
        assert_eq!(theme.zsh("target"), "fg=5,bold,standout");
        assert_eq!(theme.zsh("placeholder"), "bold,standout");
    }
}
