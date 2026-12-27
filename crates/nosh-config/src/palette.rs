//! The colors in force, worked out from the accent and the theme.
//!
//! From the design of the prompt and the line: **blue is mine, the accent is
//! theirs** (targets, users, their machines), and what is wrong has a color
//! far from the accent. The neutrals are nosbar's; nothing here paints the
//! terminal's own background.
//!
//! The command line has a hue per role besides: commands are blue, and what is
//! theirs, options, paths and variables have one each, chosen so that no two
//! are taken for one another whatever the accent is ([`Roles`]).
//!
//! A palette with a name ([`Scheme`](crate::scheme::Scheme)) says those colors
//! instead, and the rules are the same: theirs is never taken for mine, nor an
//! error for either, and everything can be read.

use crate::color::{Oklch, Rgb};
use crate::style::Color;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Mode {
    Dark,
    Light,
    /// The sixteen colors of the terminal, whatever they are.
    Ansi,
}

impl Mode {
    /// A setting: `Some(None)` follows the terminal, `None` is not a theme.
    pub fn setting(text: &str) -> Option<Option<Self>> {
        match text {
            "system" | "auto" => Some(None),
            "dark" => Some(Some(Self::Dark)),
            "light" => Some(Some(Self::Light)),
            "ansi" => Some(Some(Self::Ansi)),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Dark => "dark",
            Self::Light => "light",
            Self::Ansi => "ansi",
        }
    }

    /// The theme that goes with a background: `rgb:1616/1818/1d1d` as the
    /// terminal answers to OSC 11, `#16181d`, or the `15;0` of `$COLORFGBG`.
    pub fn of_background(text: &str) -> Option<Self> {
        if let Some((_, index)) = text.rsplit_once(';') {
            return match index.parse::<u8>().ok()? {
                7 | 15 => Some(Self::Light),
                _ => Some(Self::Dark),
            };
        }
        let color = Rgb::parse(text).or_else(|| {
            let mut parts = text.split_once(':')?.1.split('/').map(|part| {
                // One to four digits each: the first two say enough.
                let value = u32::from_str_radix(part.get(..2).unwrap_or(part), 16).ok()?;
                u8::try_from(if part.len() == 1 { value * 17 } else { value }).ok()
            });
            Some(Rgb {
                r: parts.next()??,
                g: parts.next()??,
                b: parts.next()??,
            })
        })?;
        Some(if color.oklch().l > 0.6 {
            Self::Light
        } else {
            Self::Dark
        })
    }
}

/// `accent = `: nosbar's own, one of its hues by name, or any color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Accent {
    /// The one nosbar has now, as far as it can be known.
    #[default]
    Nosbar,
    Wallpaper,
    Named(&'static str),
    Color(Rgb),
}

/// nosbar's hues, dark and light. The first is the one of `nosbar` and
/// `wallpaper` while the real one is not known.
const HUES: &[(&str, u32, u32)] = &[
    ("wallpaper", 0xf75e7d, 0xd11f42),
    ("mono", 0xe9ebef, 0x17191d),
    ("blue", 0x60a5fa, 0x2f6fe0),
    ("teal", 0x3fd0bd, 0x0b7d74),
    ("green", 0x6fd98f, 0x1a8042),
    ("yellow", 0xf7cf5a, 0x946500),
    ("orange", 0xfb9f55, 0xbd5005),
    ("red", 0xff7385, 0xd32046),
    ("pink", 0xf490c4, 0xc2347e),
    ("purple", 0xb79af7, 0x7a4bd8),
    ("slate", 0x9cabc0, 0x56657c),
];

impl Accent {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "nosbar" => Some(Self::Nosbar),
            "wallpaper" => Some(Self::Wallpaper),
            _ => HUES
                .iter()
                .find(|h| h.0 == text)
                .map(|h| Self::Named(h.0))
                .or_else(|| Rgb::parse(text).map(Self::Color)),
        }
    }

    pub fn name(self) -> String {
        match self {
            Self::Nosbar => "nosbar".to_owned(),
            Self::Wallpaper => "wallpaper".to_owned(),
            Self::Named(name) => name.to_owned(),
            Self::Color(rgb) => rgb.to_string(),
        }
    }

    fn rgb(self, light: bool) -> Rgb {
        let name = match self {
            Self::Color(rgb) => return rgb,
            Self::Named(name) => name,
            Self::Nosbar | Self::Wallpaper => "wallpaper",
        };
        let hue = HUES.iter().find(|h| h.0 == name).unwrap_or(&HUES[0]);
        Rgb::from(if light { hue.2 } else { hue.1 })
    }
}

/// `mine = `: the blue it comes with, or another hue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mine {
    #[default]
    Auto,
    Sky,
    Teal,
    Amber,
    Purple,
}

/// `error = `
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ErrorHue {
    /// The first of red, amber and magenta that is far from the accent.
    #[default]
    Auto,
    Amber,
    Red,
    Magenta,
}

/// The names a style can use instead of a number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Token {
    /// Theirs: targets, hosts, users.
    Accent,
    /// The background of what is marked as theirs.
    AccentDim,
    /// The accent, as far towards the text as it takes to be read on
    /// `accent-dim`: the target of now.
    AccentStrong,
    /// Mine: my files, my address, my aliases.
    Mine,
    /// The folder of a long path.
    Mine2,
    Error,
    Text,
    /// Between `text` and `dim`: strings, commands that run others.
    Soft,
    Dim,
    /// What is better not read: secrets, comments.
    Faint,
    /// What is drawn and says nothing: the frame, the rule, what goes between
    /// two pieces.
    Frame,
    /// A background a little apart from the terminal's.
    Box,
    /// First and last folder, repository, engagement.
    Anchor,
    /// A folder's name cut short.
    Short,
    /// Changes in git.
    Change,
    /// `❯` after a command that failed.
    Pale,
    /// Theirs in the command line: the accent, or another hue when the accent
    /// would be taken for a command or for something of mine.
    Theirs,
    TheirsDim,
    /// As `accent-strong`, over `theirs-dim`.
    TheirsStrong,
    Command,
    /// What runs another command, and the shell's own words.
    Runner,
    Option,
    String,
    Path,
    /// The folders of a long path.
    Path2,
    /// Variables, numbers and patterns.
    Var,
}

/// Each token's name, and its color among the sixteen of the terminal (none:
/// the terminal's own).
const TOKENS: &[(Token, &str, Option<u8>)] = &[
    (Token::Accent, "accent", Some(5)),
    (Token::AccentDim, "accent-dim", Some(8)),
    (Token::AccentStrong, "accent-strong", Some(5)),
    (Token::Mine, "mine", Some(4)),
    (Token::Mine2, "mine2", Some(4)),
    (Token::Error, "error", Some(1)),
    (Token::Text, "text", None),
    (Token::Soft, "soft", None),
    (Token::Dim, "dim", Some(8)),
    (Token::Faint, "faint", Some(8)),
    (Token::Frame, "frame", Some(8)),
    (Token::Box, "box", Some(8)),
    (Token::Anchor, "anchor", Some(12)),
    (Token::Short, "short", Some(8)),
    (Token::Change, "change", Some(6)),
    (Token::Pale, "pale", None),
    (Token::Theirs, "theirs", Some(5)),
    (Token::TheirsDim, "theirs-dim", Some(8)),
    (Token::TheirsStrong, "theirs-strong", Some(5)),
    (Token::Command, "command", Some(4)),
    (Token::Runner, "runner", Some(12)),
    (Token::Option, "option", Some(6)),
    (Token::String, "string", Some(12)),
    (Token::Path, "path", Some(2)),
    (Token::Path2, "path2", Some(2)),
    (Token::Var, "var", Some(3)),
];

impl Token {
    pub fn parse(name: &str) -> Option<Self> {
        TOKENS.iter().find(|t| t.1 == name).map(|t| t.0)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    pub mode: Mode,
    /// The accent alone does not tell theirs from mine (it is gray, or as
    /// blue as mine). The prompt marks theirs with `accent-dim` then; the
    /// command line has `theirs`, which is another hue.
    pub marked: bool,
    /// The background these colors are for, to draw a sample over it. nosh
    /// does not paint it. `None`: whatever the terminal has.
    pub ground: Option<Rgb>,
    /// In the order of `TOKENS`.
    colors: [Color; TOKENS.len()],
}

/// A usual background of each theme, to work out contrasts only.
const BACKGROUNDS: (u32, u32) = (0x16181d, 0xfafafb);
/// The one that is hardest to read on, of the ones people use.
const HARDEST: (u32, u32) = (0x1e1e2e, 0xfafafb);
const RED: f64 = 22.0;
/// Theirs, when it is not the accent: amber, a little warmer.
const GOLD: f64 = 74.0;
const AMBER: f64 = 78.0;
const LIME: f64 = 130.0;
const GREEN: f64 = 145.0;
const TEAL: f64 = 195.0;
const BLUE: f64 = 255.0;
const INDIGO: f64 = 297.0;
const VIOLET: f64 = 305.0;
const MAGENTA: f64 = 345.0;

/// A hue at the lightness and chroma of its use in each theme.
fn tone(h: f64, light: bool, strong: bool) -> Rgb {
    let (l, c) = match (light, strong) {
        (true, true) => (0.52, 0.16),
        (true, false) => (0.52, 0.115),
        // Red and magenta go darker: light, they turn salmon.
        (false, true) => (if h == AMBER { 0.80 } else { 0.72 }, 0.15),
        (false, false) => (0.77, 0.09),
    };
    Oklch { l, c, h }.rgb()
}

/// A hue as a role of the command line has it: theirs is the most vivid.
fn role(h: f64, light: bool, theirs: bool) -> Rgb {
    let (l, c) = match (light, theirs) {
        (true, true) => (0.53, 0.16),
        (true, false) => (0.50, 0.14),
        (false, true) => (0.82, 0.14),
        // As light as the others, violet is nearly the blue of the strings.
        (false, false) if apart(h, VIOLET) < 20.0 => (0.77, 0.14),
        (false, false) => (0.82, 0.12),
    };
    Oklch { l, c, h }.rgb()
}

/// A color of the same hue, as light or as dark as it takes to be read.
fn legible(color: Rgb, on: Rgb, goal: f64, light: bool) -> Rgb {
    let Oklch { l, c, h } = color.oklch();
    let step = if light { -0.01 } else { 0.01 };
    (0..100)
        .map(|n| match n {
            0 => color,
            _ => Oklch {
                l: l + step * f64::from(n),
                c,
                h,
            }
            .rgb(),
        })
        .find(|c| c.contrast(on) >= goal)
        .unwrap_or(color)
}

/// Of two backgrounds, the one that is harder to read on.
fn harder(a: Rgb, b: Rgb, light: bool) -> Rgb {
    let far = Rgb::from(if light { 0 } else { 0xffffff });
    if a.contrast(far) <= b.contrast(far) {
        a
    } else {
        b
    }
}

/// How different two colors look: 0.02 is the least that can be seen.
pub(crate) fn distance(a: Rgb, b: Rgb) -> f64 {
    let place = |c: Rgb| {
        let Oklch { l, c, h } = c.oklch();
        let h = h.to_radians();
        [l, c * h.cos(), c * h.sin()]
    };
    let (a, b) = (place(a), place(b));
    let sum: f64 = a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum();
    sum.sqrt()
}

/// From here on two colors of a palette are not taken for one another.
const DISTANT: f64 = 0.095;

/// The first of some colors that cannot be taken for any of others, or the one
/// that is farthest from them.
fn clearest(colors: &[Option<Rgb>], others: &[Rgb]) -> Option<Rgb> {
    let there = || colors.iter().flatten().copied();
    there()
        .find(|c| far(*c, others) >= DISTANT)
        .or_else(|| there().max_by(|a, b| far(*a, others).total_cmp(&far(*b, others))))
}

/// How far a color is from the closest of others.
fn far(color: Rgb, others: &[Rgb]) -> f64 {
    let each = others.iter().map(|o| distance(color, *o));
    each.fold(f64::INFINITY, f64::min)
}

/// The background of what is marked with a color.
fn dimmed(color: Rgb, background: Rgb, light: bool) -> Rgb {
    color.over(background, if light { 0.20 } else { 0.22 })
}

/// A color as far towards the text as it takes to be read on a mark.
fn read_on(color: Rgb, on: Rgb, text: Rgb) -> Rgb {
    (0..=20)
        .map(|step| text.over(color, f64::from(step) / 20.0))
        .find(|c| c.contrast(on) >= 4.5)
        .unwrap_or(text)
}

fn apart(a: f64, b: f64) -> f64 {
    let d = (a - b).abs() % 360.0;
    d.min(360.0 - d)
}

/// How far from blue and from mine a hue has to be to say "theirs", in
/// degrees. nosbar's purple is at 43.
const THEIRS_APART: f64 = 45.0;
/// How far the other roles have to be from theirs, which matters most, and
/// from the rest.
const ROLE_APART: (f64, f64) = (50.0, 42.0);

/// The hues of a command line.
struct Roles {
    /// `None`: the accent itself.
    theirs: Option<f64>,
    error: f64,
    option: Option<f64>,
    path: Option<f64>,
    var: Option<f64>,
}

impl Roles {
    /// `accent` is its hue, or none if it is gray or pale; `mine` and `error`
    /// are the ones the settings ask for.
    ///
    /// The accent is theirs while it is at [`THEIRS_APART`] from the blue of
    /// the commands and from mine. If not, theirs is gold, or the next one
    /// that is far from mine and from an error. The other roles take the first
    /// hue of their own list that is far from all of these, or none.
    fn new(accent: Option<f64>, mine: f64, error: Option<f64>) -> Self {
        let clear = |h: f64| apart(h, BLUE).min(apart(h, mine)) >= THEIRS_APART;
        let another = match accent {
            Some(h) if clear(h) => None,
            _ => [GOLD, GREEN, MAGENTA]
                .into_iter()
                .find(|h| clear(*h) && error.is_none_or(|e| apart(*h, e) >= THEIRS_APART)),
        };
        let theirs = another.or(accent).unwrap_or(GOLD);
        let error = error.unwrap_or_else(|| wrong(theirs));
        let mut taken = vec![BLUE, mine, error];
        let mut role = |list: &[f64]| {
            let free = |h: &&f64| {
                apart(**h, theirs) >= ROLE_APART.0
                    && taken.iter().all(|t| apart(**h, *t) >= ROLE_APART.1)
            };
            let found = list.iter().find(free).copied();
            taken.extend(found);
            found
        };
        Self {
            theirs: another,
            error,
            option: role(&[TEAL, VIOLET, INDIGO, GREEN, MAGENTA]),
            path: role(&[GREEN, LIME, AMBER, TEAL]),
            var: role(&[VIOLET, INDIGO, AMBER, MAGENTA]),
        }
    }
}

/// The first of red, amber and magenta that is far from a hue.
fn wrong(from: f64) -> f64 {
    [RED, AMBER, MAGENTA]
        .into_iter()
        .find(|e| apart(from, *e) >= 50.0)
        .unwrap_or(MAGENTA)
}

impl Palette {
    pub fn new(mode: Mode, accent: Accent, mine: Mine, error: ErrorHue) -> Self {
        if mode == Mode::Ansi {
            let colors = TOKENS.map_colors(|t| t.2.map_or(Color::Default, Color::Index));
            return Self {
                mode,
                marked: false,
                ground: None,
                colors,
            };
        }
        let light = mode == Mode::Light;
        let pick = |dark: u32, bright: u32| Rgb::from(if light { bright } else { dark });
        let background = pick(BACKGROUNDS.0, BACKGROUNDS.1);
        let text = pick(0xdce2ec, 0x17191d);
        let dim = pick(0x8f99b5, 0x555d73);
        let accent = accent.rgb(light);
        let Oklch { c, h, .. } = accent.oklch();
        // slate and mono have no hue to keep away from.
        let gray = c < 0.05;

        let error = match error {
            ErrorHue::Red => Some(RED),
            ErrorHue::Amber => Some(AMBER),
            ErrorHue::Magenta => Some(MAGENTA),
            ErrorHue::Auto => None,
        };
        let hue = match mine {
            Mine::Auto => None,
            Mine::Sky => Some(235.0),
            Mine::Teal => Some(185.0),
            Mine::Amber => Some(78.0),
            Mine::Purple => Some(300.0),
        };
        let (mine, anchor, change) = match hue {
            // The blues it comes with.
            None => (
                pick(0x60a5fa, 0x2563cf),
                pick(0x4fb3f9, 0x0a6cba),
                pick(0xa3c4f3, 0x1e4a94),
            ),
            Some(h) => {
                let mine = tone(h, light, false);
                (mine, mine, mine.over(text, 0.55))
            }
        };
        // Among letters a pale color is as good as white.
        let roles = Roles::new((c >= 0.07).then_some(h), hue.unwrap_or(BLUE), error);
        let hardest = pick(HARDEST.0, HARDEST.1);
        let theirs = match roles.theirs {
            Some(h) => role(h, light, true),
            None => legible(accent, hardest, 4.5, light),
        };
        let [marked, marked_line] = [accent, theirs].map(|c| dimmed(c, background, light));
        let runner = pick(0x93c5fd, 0x0a6cba);
        // Without a hue of its own, a role is plain.
        let own = |h: Option<f64>| h.map_or(text, |h| role(h, light, false));
        let color = |token| match token {
            Token::Accent => accent,
            Token::AccentDim => marked,
            Token::AccentStrong => read_on(accent, marked, text),
            Token::Theirs => theirs,
            Token::TheirsDim => marked_line,
            Token::TheirsStrong => read_on(theirs, marked_line, text),
            Token::Command => pick(0x60a5fa, 0x2563cf),
            Token::Runner => runner,
            Token::Option => own(roles.option),
            Token::String => pick(0xa3c4f3, 0x1e4a94),
            Token::Path => own(roles.path),
            Token::Path2 => own(roles.path).faded(hardest, 4.8),
            Token::Var => own(roles.var),
            Token::Mine => mine,
            Token::Mine2 => mine.faded(background, 4.6),
            Token::Error => tone(roles.error, light, true),
            Token::Text => text,
            Token::Soft => pick(0xb4bcd0, 0x454c60),
            Token::Dim => dim,
            Token::Faint | Token::Frame => dim.faded(background, 3.6),
            Token::Box => pick(0x2a2d35, 0xeaecf1),
            Token::Anchor => anchor,
            Token::Short => pick(0x8792a8, 0x667085),
            Token::Change => change,
            Token::Pale => pick(0xdbeafe, 0x17191d),
        };
        Self {
            mode,
            marked: gray || apart(h, BLUE) < 50.0,
            ground: Some(background),
            colors: TOKENS.map_colors(|t| Color::Rgb(color(t.0))),
        }
    }

    /// These colors with what a palette says over them; `look` is what the
    /// settings say by hand, which goes over the palette.
    pub fn with(mode: Mode, look: &crate::section::Look) -> Self {
        let scheme = look.scheme();
        let said = scheme.of(mode);
        if said.is_empty() {
            return Self::new(mode, look.accent, look.mine, look.error);
        }
        let light = mode == Mode::Light;
        let ground = scheme.ground(mode);
        let usual = Rgb::from(if light { HARDEST.1 } else { HARDEST.0 });
        let hardest = harder(ground, usual, light);
        let says = |token| said.iter().find(|s| s.token == token);
        let quiet = says(Token::Box).map(|s| s.color);
        let of = |token| {
            let said = says(token)?;
            if said.by_hand || token == Token::Box {
                return Some(said.color);
            }
            let color = legible(said.color, hardest, 4.5, light);
            // And over the background of a piece.
            let goal = if token == Token::Text { 4.5 } else { 4.0 };
            Some(quiet.map_or(color, |on| legible(color, on, goal, light)))
        };
        // What the settings say by hand is not the palette's to say.
        let own_accent = of(Token::Accent);
        let accent = own_accent.filter(|_| look.accent == Accent::Nosbar);
        let mine = of(Token::Mine).filter(|_| look.mine == Mine::Auto);
        let error = of(Token::Error).filter(|_| look.error == ErrorHue::Auto);

        let color = accent.map_or(look.accent, Accent::Color);
        let mut palette = Self::new(mode, color, look.mine, look.error);
        palette.ground = Some(ground);
        let mut set = |token, color: Option<Rgb>| {
            if let Some(color) = color {
                palette.set(token, color);
            }
            palette.rgb(token)
        };
        let text = set(Token::Text, of(Token::Text));
        let dim = set(Token::Dim, of(Token::Dim));
        let command = set(Token::Command, of(Token::Command));
        let path = set(Token::Path, of(Token::Path));
        let roles = [Token::Option, Token::String, Token::Var].map(|t| set(t, of(t)));
        let is_mine = set(Token::Mine, mine);
        set(Token::Box, of(Token::Box));

        // The ones that come from another are said with it.
        let shade = |from: Token, shade: Rgb| of(from).map(|_| shade);
        let faint = of(Token::Faint).or(shade(Token::Dim, dim.faded(hardest, 3.2)));
        set(Token::Faint, faint);
        set(Token::Frame, of(Token::Frame).or(faint));
        set(Token::Short, shade(Token::Dim, dim));
        let soft = shade(Token::Dim, text.over(dim, 0.5));
        set(Token::Soft, of(Token::Soft).or(soft));
        let runner = shade(Token::Command, text.over(command, 0.45));
        set(Token::Runner, of(Token::Runner).or(runner));
        set(Token::Path2, shade(Token::Path, path.faded(hardest, 4.8)));
        set(Token::Anchor, mine);
        set(Token::Mine2, mine.map(|c| c.faded(hardest, 4.6)));
        set(Token::Pale, mine.map(|c| text.over(c, 0.7)));
        let change = of(Token::Change).filter(|_| look.mine == Mine::Auto);
        set(Token::Change, change.or(mine.map(|c| c.over(text, 0.55))));

        // Theirs: the first that nothing else in the line can be taken for.
        // An accent of the settings may be somebody's color here.
        let read = |c: Rgb| legible(c, hardest, 4.5, light);
        let (is_accent, usual) = (set(Token::Accent, None), set(Token::Theirs, None));
        let others = [command, is_mine, path, roles[0], roles[1], roles[2]];
        let theirs = [
            of(Token::Theirs),
            Some(read(is_accent)),
            own_accent,
            Some(read(usual)),
        ];
        let theirs = clearest(&theirs, &others).unwrap_or(usual);
        set(Token::Theirs, Some(theirs));
        for (color, on, strong) in [
            (is_accent, Token::AccentDim, Token::AccentStrong),
            (theirs, Token::TheirsDim, Token::TheirsStrong),
        ] {
            let mark = dimmed(color, ground, light);
            set(on, Some(mark));
            set(strong, Some(read_on(color, mark, text)));
        }
        // And what is wrong is not taken for any of those.
        let usual = Some(read(set(Token::Error, None)));
        let [red, amber, magenta] = [RED, AMBER, MAGENTA].map(|h| Some(read(tone(h, light, true))));
        let all = [error, usual, red, amber, magenta];
        let others = [is_accent, theirs, command, is_mine, roles[0]];
        // Without room for one more, the line matters more than the mark.
        let wrong = clearest(&all, &others).filter(|c| far(*c, &others) >= DISTANT);
        set(Token::Error, wrong.or_else(|| clearest(&all, &others[1..])));
        palette.marked = is_accent.oklch().c < 0.05 || distance(is_accent, is_mine) < DISTANT;
        palette
    }

    /// A color that is not one of the terminal's own.
    fn rgb(&self, token: Token) -> Rgb {
        match self.color(token) {
            Color::Rgb(rgb) => rgb,
            _ => Rgb::from(0),
        }
    }

    fn set(&mut self, token: Token, color: Rgb) {
        if let Some(at) = TOKENS.iter().position(|t| t.0 == token) {
            self.colors[at] = Color::Rgb(color);
        }
    }

    pub fn color(&self, token: Token) -> Color {
        TOKENS
            .iter()
            .position(|t| t.0 == token)
            .map_or(Color::Default, |at| self.colors[at])
    }
}

type Row = (Token, &'static str, Option<u8>);

trait MapColors {
    fn map_colors(&self, color: impl Fn(&Row) -> Color) -> [Color; TOKENS.len()];
}

impl MapColors for [Row] {
    fn map_colors(&self, color: impl Fn(&Row) -> Color) -> [Color; TOKENS.len()] {
        std::array::from_fn(|at| self.get(at).map_or(Color::Default, &color))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn palette(mode: Mode, accent: &str) -> Palette {
        let accent = Accent::parse(accent).unwrap();
        Palette::new(mode, accent, Mine::Auto, ErrorHue::Auto)
    }

    fn hex(palette: &Palette, token: Token) -> String {
        match palette.color(token) {
            Color::Rgb(rgb) => rgb.to_string().to_uppercase(),
            other => format!("{other:?}"),
        }
    }

    /// Worked out apart, by hand: accent, error,
    /// accent-dim, faint, mine2, marked.
    const DARK: &[(&str, &str, &str, &str, bool)] = &[
        ("wallpaper", "#F75E7D", "#F2B036", "#482732", false),
        ("yellow", "#F7CF5A", "#F47A79", "#48402A", false),
        ("slate", "#9CABC0", "#F47A79", "#333841", true),
        ("mono", "#E9EBEF", "#F47A79", "#44464B", true),
        ("blue", "#60A5FA", "#F47A79", "#26374E", true),
        ("teal", "#3FD0BD", "#F47A79", "#1F4040", false),
        ("green", "#6FD98F", "#F47A79", "#2A4236", false),
        ("orange", "#FB9F55", "#E57BBA", "#483629", false),
        ("red", "#FF7385", "#F2B036", "#492C34", false),
        ("pink", "#F490C4", "#F2B036", "#473242", false),
        ("purple", "#B79AF7", "#F47A79", "#39354D", true),
    ];
    const LIGHT: &[(&str, &str, &str, &str, bool)] = &[
        ("wallpaper", "#D11F42", "#8B6001", "#F2CED6", false),
        ("yellow", "#946500", "#B3363D", "#E6DCC9", false),
        ("slate", "#56657C", "#B3363D", "#D9DCE2", true),
        ("mono", "#17191D", "#B3363D", "#CDCDCF", true),
        ("blue", "#2F6FE0", "#B3363D", "#D1DEF6", true),
        ("teal", "#0B7D74", "#B3363D", "#CAE1E0", false),
        ("green", "#1A8042", "#B3363D", "#CDE2D6", false),
        ("orange", "#BD5005", "#A5397E", "#EED8CA", false),
        ("red", "#D32046", "#8B6001", "#F2CED7", false),
        ("pink", "#C2347E", "#8B6001", "#EFD2E2", false),
        ("purple", "#7A4BD8", "#B3363D", "#E0D7F4", true),
    ];

    #[test]
    fn the_colors_are_those_of_the_design() {
        for (mode, table, faint, mine2) in [
            (Mode::Dark, DARK, "#687084", "#4E83C5"),
            (Mode::Light, LIGHT, "#7E8495", "#3871D3"),
        ] {
            for (name, accent, error, dim, marked) in table {
                let got = palette(mode, name);
                let seen = (
                    hex(&got, Token::Accent),
                    hex(&got, Token::Error),
                    hex(&got, Token::AccentDim),
                    hex(&got, Token::Faint),
                    hex(&got, Token::Mine2),
                    got.marked,
                );
                let want = (*accent, *error, *dim, faint, mine2, *marked);
                let want = (
                    want.0.to_owned(),
                    want.1.to_owned(),
                    want.2.to_owned(),
                    want.3.to_owned(),
                    want.4.to_owned(),
                    want.5,
                );
                assert_eq!(seen, want, "{name} in {mode:?}");
            }
        }
    }

    #[test]
    fn mine_can_have_another_hue() {
        for (mode, mine, want) in [
            (Mode::Dark, Mine::Sky, ["#79BEE6", "#5887A4", "#A6CEE9"]),
            (Mode::Dark, Mine::Purple, ["#BDA7E6", "#8879A6", "#CBC2E9"]),
            (Mode::Light, Mine::Teal, ["#037A70", "#128278", "#0C4E4B"]),
            (Mode::Light, Mine::Amber, ["#8A6004", "#936C18", "#56400F"]),
        ] {
            let got = Palette::new(mode, Accent::Nosbar, mine, ErrorHue::Auto);
            let seen = [Token::Mine, Token::Mine2, Token::Change].map(|t| hex(&got, t));
            assert_eq!(seen, want, "{mine:?} in {mode:?}");
        }
    }

    #[test]
    fn what_has_to_be_read_can_be_read() {
        for (mode, background) in [(Mode::Dark, 0x16181d), (Mode::Light, 0xfafafb)] {
            for (name, ..) in DARK {
                let palette = palette(mode, name);
                for (token, called, _) in TOKENS {
                    let least = match token {
                        Token::Box | Token::AccentDim | Token::TheirsDim => continue,
                        Token::Faint | Token::Frame => 3.5,
                        _ => 4.5,
                    };
                    let Color::Rgb(color) = palette.color(*token) else {
                        unreachable!()
                    };
                    let got = color.contrast(Rgb::from(background));
                    assert!(got >= least, "{called} with {name} in {mode:?}: {got:.2}");
                    // The target goes on its own background.
                    let mark = match token {
                        Token::AccentStrong => Token::AccentDim,
                        Token::TheirsStrong => Token::TheirsDim,
                        _ => continue,
                    };
                    if let Color::Rgb(marked) = palette.color(mark) {
                        assert!(color.contrast(marked) >= 4.5, "{name} in {mode:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_background_says_the_theme() {
        for (text, want) in [
            ("rgb:1616/1818/1d1d", Some(Mode::Dark)),
            ("rgb:fafa/fafa/fbfb", Some(Mode::Light)),
            ("rgb:ff/ff/ff", Some(Mode::Light)),
            ("rgba:0000/0000/0000/8000", Some(Mode::Dark)),
            ("#fafafb", Some(Mode::Light)),
            ("15;0", Some(Mode::Dark)),
            ("0;default;15", Some(Mode::Light)),
            ("", None),
            ("rgb:zz/1/1", None),
            ("ñ:ñ/ñ/ñ", None),
        ] {
            assert_eq!(Mode::of_background(text), want, "{text:?}");
        }
    }
}
