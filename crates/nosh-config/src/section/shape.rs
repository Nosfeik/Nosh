//! How a prompt is drawn, whatever it says. A layout is a value of [`Shape`];
//! a setting changes one of its fields.

use super::typed::Typed;
use super::{INVALID, Reader, set, set_name};
use crate::describe::Choice;
use toml_edit::Table;

/// `rows = `: where everything but the command goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rows {
    /// At both sides of the command. The right one yields as you type.
    One,
    /// In a line over it.
    Above,
    /// In a line under it, which goes away with Enter.
    Below,
}

/// `sides = `: how the pieces are split.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sides {
    /// Each one has its own.
    Split,
    Left,
    Right,
}

/// `fill = `: what is behind the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    None,
    /// One background from side to side. Only for a line without the command.
    Band,
    /// Each piece over the same quiet background, and the one that is wrong
    /// over its color.
    Soft,
    /// Each piece over its color.
    Solid,
}

/// `joint = `: what goes between two pieces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Joint {
    /// Nothing of its own: air, or the thread the pieces hang from when the
    /// gap has one. With a background, each piece is an island.
    Space,
    Dot,
    Bar,
    Slash,
    /// From here on, one background ends in the next with this shape; between
    /// two that are the same, or without any, its outline.
    Flat,
    Point,
    Round,
    Slant,
    /// Any other text, as it was typed.
    Typed(Typed),
}

impl Joint {
    /// It is a sign over the background, and not a way to go into the next.
    pub fn is_sign(self) -> bool {
        matches!(self, Self::Dot | Self::Bar | Self::Slash | Self::Typed(_))
    }
}

/// `ends = `: how a background starts and ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ends {
    Flat,
    Point,
    Round,
    Slant,
    Fade,
}

/// `frame = `: what holds the lines together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    None,
    Left,
    Right,
    Both,
    /// A bar down the left, in the accent or in the color of what is wrong.
    Rail,
    /// A line over the prompt, from side to side.
    Rule,
}

/// `gap = `: what is between the left and the right, in a line of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gap {
    Blank,
    Dots,
    Line,
}

/// `sign = `: what is just before the command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    None,
    Arrow,
    /// Any other text, as it was typed.
    Typed(Typed),
}

/// `icons = `
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Icons {
    None,
    /// Where the text does not say what it is.
    Few,
    Many,
}

pub const ROWS: &[(&str, Rows)] = &[
    ("one", Rows::One),
    ("above", Rows::Above),
    ("below", Rows::Below),
];

pub const SIDES: &[(&str, Sides)] = &[
    ("split", Sides::Split),
    ("left", Sides::Left),
    ("right", Sides::Right),
];

pub const FILL: &[(&str, Fill)] = &[
    ("none", Fill::None),
    ("band", Fill::Band),
    ("soft", Fill::Soft),
    ("solid", Fill::Solid),
];

pub const JOINT: &[(&str, Joint)] = &[
    ("space", Joint::Space),
    ("dot", Joint::Dot),
    ("bar", Joint::Bar),
    ("slash", Joint::Slash),
    ("flat", Joint::Flat),
    ("point", Joint::Point),
    ("round", Joint::Round),
    ("slant", Joint::Slant),
];

pub const ENDS: &[(&str, Ends)] = &[
    ("flat", Ends::Flat),
    ("point", Ends::Point),
    ("round", Ends::Round),
    ("slant", Ends::Slant),
    ("fade", Ends::Fade),
];

pub const FRAME: &[(&str, Frame)] = &[
    ("none", Frame::None),
    ("left", Frame::Left),
    ("right", Frame::Right),
    ("both", Frame::Both),
    ("rail", Frame::Rail),
    ("rule", Frame::Rule),
];

pub const GAP: &[(&str, Gap)] = &[
    ("blank", Gap::Blank),
    ("dots", Gap::Dots),
    ("line", Gap::Line),
];

pub const SIGN: &[(&str, Sign)] = &[("none", Sign::None), ("arrow", Sign::Arrow)];

pub const ICONS: &[(&str, Icons)] = &[
    ("none", Icons::None),
    ("few", Icons::Few),
    ("many", Icons::Many),
];

/// `words = `: `~/app` or `in ~/app`.
pub const WORDS: &[(&str, bool)] = &[("few", false), ("many", true)];

macro_rules! shape {
    ($($(#[$doc:meta])* $field:ident: $type:ident = $names:ident $(or $typed:ident)?;)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub struct Shape {
            $($(#[$doc])* pub $field: $type,)*
        }

        /// What the settings change of the shape of the layout.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
        pub struct Reshape {
            $(pub $field: Option<$type>,)*
        }

        impl Reshape {
            /// The keys, as they are in the file.
            pub const KEYS: &[&str] = &[$(stringify!($field),)*];

            pub(super) fn read(keys: &mut Reader<'_>, last: &Self) -> Self {
                Self {
                    $($field: keys.get_or_say(stringify!($field), None, &last.$field, |value| {
                        let text = value.as_str().ok_or(INVALID)?;
                        // The layout's own.
                        if text == "auto" {
                            return Ok(None);
                        }
                        if let Some((_, named)) = $names.iter().find(|n| n.0 == text) {
                            return Ok(Some(*named));
                        }
                        $(return Typed::new(text).map(|text| Some($type::$typed(text)));)?
                        #[allow(unreachable_code)]
                        Err(INVALID)
                    }),)*
                }
            }

            pub(super) fn write(&self, before: &Self, root: &mut Table) {
                $(match (self.$field, before.$field) {
                    (now, was) if now == was => {}
                    // Written even if it was somebody else's before.
                    (Some(now), _) => {
                        if let Some((name, _)) = $names.iter().find(|n| n.1 == now) {
                            set(root, stringify!($field), *name);
                        }
                        $(if let $type::$typed(text) = now {
                            set(root, stringify!($field), text.as_str());
                        })?
                    }
                    (None, _) => set(root, stringify!($field), "auto"),
                })*
            }

            /// All of a shape, said by hand.
            pub fn whole(shape: Shape) -> Self {
                Self {
                    $($field: Some(shape.$field),)*
                }
            }

            pub fn over(&self, shape: Shape) -> Shape {
                Shape {
                    $($field: self.$field.unwrap_or(shape.$field),)*
                }
            }
        }
    };
}

shape! {
    rows: Rows = ROWS;
    sides: Sides = SIDES;
    fill: Fill = FILL;
    joint: Joint = JOINT or Typed;
    ends: Ends = ENDS;
    frame: Frame = FRAME;
    gap: Gap = GAP;
    sign: Sign = SIGN or Typed;
    icons: Icons = ICONS;
    words: bool = WORDS;
}

/// `layout = `: a shape with a name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    #[default]
    Classic,
    Side,
    Above,
    Below,
    Islands,
    /// Dots from side to side, for the ghost to eat.
    Trail,
    /// A bar down the left, which changes with how things went.
    Rail,
    /// Nothing but words.
    Whisper,
    /// The pieces hang from the frame.
    Crypt,
    /// A color for each piece, cut at a slant.
    Ribbon,
    /// A color for each piece that fades away, beside the command.
    Mist,
}

pub const LAYOUT: &[(&str, Layout)] = &[
    ("classic", Layout::Classic),
    ("side", Layout::Side),
    ("above", Layout::Above),
    ("below", Layout::Below),
    ("islands", Layout::Islands),
    ("trail", Layout::Trail),
    ("rail", Layout::Rail),
    ("whisper", Layout::Whisper),
    ("crypt", Layout::Crypt),
    ("ribbon", Layout::Ribbon),
    ("mist", Layout::Mist),
];

/// How the configurators call them, in the order they are offered.
pub const LAYOUTS: &[Choice] = &[
    Choice::new("classic", ["Clásico", "Classic"]),
    Choice::new("side", ["De lado", "Side"]),
    Choice::new("above", ["Ficha", "Card"]),
    Choice::new("below", ["Al pie", "Below"]),
    Choice::new("islands", ["Islas", "Islands"]),
    Choice::new("trail", ["Rastro", "Trail"]),
    Choice::new("rail", ["Riel", "Rail"]),
    Choice::new("whisper", ["Susurro", "Whisper"]),
    Choice::new("crypt", ["Cripta", "Crypt"]),
    Choice::new("ribbon", ["Listón", "Ribbon"]),
    Choice::new("mist", ["Niebla", "Mist"]),
];

/// The one the others are told from.
const PLAIN: Shape = Shape {
    rows: Rows::One,
    sides: Sides::Split,
    fill: Fill::None,
    joint: Joint::Space,
    ends: Ends::Flat,
    frame: Frame::None,
    gap: Gap::Blank,
    sign: Sign::None,
    icons: Icons::None,
    words: false,
};

impl Layout {
    pub fn shape(self) -> Shape {
        match self {
            Self::Classic => Shape {
                sign: Sign::Arrow,
                icons: Icons::Few,
                ..PLAIN
            },
            Self::Side => Shape {
                sides: Sides::Right,
                ..PLAIN
            },
            Self::Above => Shape {
                rows: Rows::Above,
                fill: Fill::Band,
                ends: Ends::Round,
                ..PLAIN
            },
            Self::Below => Shape {
                rows: Rows::Below,
                ..PLAIN
            },
            Self::Islands => Shape {
                rows: Rows::Above,
                fill: Fill::Soft,
                ends: Ends::Round,
                sign: Sign::Arrow,
                icons: Icons::Many,
                ..PLAIN
            },
            Self::Trail => Shape {
                rows: Rows::Above,
                gap: Gap::Dots,
                sign: Sign::Arrow,
                icons: Icons::Few,
                ..PLAIN
            },
            Self::Rail => Shape {
                rows: Rows::Above,
                frame: Frame::Rail,
                sign: Sign::Arrow,
                icons: Icons::Many,
                ..PLAIN
            },
            Self::Whisper => Shape {
                rows: Rows::Above,
                sign: Sign::Arrow,
                words: true,
                ..PLAIN
            },
            Self::Crypt => Shape {
                rows: Rows::Above,
                frame: Frame::Both,
                gap: Gap::Line,
                sign: Sign::Arrow,
                icons: Icons::Few,
                ..PLAIN
            },
            Self::Ribbon => Shape {
                rows: Rows::Above,
                fill: Fill::Solid,
                joint: Joint::Slant,
                ends: Ends::Slant,
                sign: Sign::Arrow,
                icons: Icons::Many,
                ..PLAIN
            },
            Self::Mist => Shape {
                fill: Fill::Solid,
                joint: Joint::Flat,
                ends: Ends::Fade,
                sign: Sign::Arrow,
                icons: Icons::Few,
                ..PLAIN
            },
        }
    }

    pub fn name(self) -> &'static str {
        LAYOUT.iter().find(|l| l.1 == self).map_or("", |l| l.0)
    }
}

/// `charset = `: what the font of the terminal can draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Charset {
    /// A Nerd Font, except in the console.
    #[default]
    Auto,
    Nerd,
    /// The ones of before 2023, with other places for many drawings.
    Nerd2,
    Unicode,
    Ascii,
}

pub const CHARSET: &[(&str, Charset)] = &[
    ("auto", Charset::Auto),
    ("nerd", Charset::Nerd),
    ("nerd2", Charset::Nerd2),
    ("unicode", Charset::Unicode),
    ("ascii", Charset::Ascii),
];

/// `keep = `: which prompts stay whole after Enter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Keep {
    #[default]
    None,
    /// The first one in each folder.
    Moved,
    All,
}

pub const KEEP: &[(&str, Keep)] = &[
    ("none", Keep::None),
    ("moved", Keep::Moved),
    ("all", Keep::All),
];

pub(super) fn write_names(
    root: &mut Table,
    (charset, was): (Charset, Charset),
    (keep, kept): (Keep, Keep),
) {
    set_name(root, "charset", CHARSET, charset, was);
    set_name(root, "keep", KEEP, keep, kept);
}
