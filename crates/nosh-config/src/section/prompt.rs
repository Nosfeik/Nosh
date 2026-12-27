//! The prompt: `layout`, `pieces`, `mark`, `past`, `spacing` and `slow`. What
//! each one means is in `nosh-prompt`, which draws it.

use super::{Reader, Section, set, set_name};
use toml_edit::{Array, Table};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Layout {
    #[default]
    Classic,
    Side,
    Above,
    Below,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Piece {
    Result,
    Machine,
    Dir,
    Git,
    Vpn,
    Target,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mark {
    #[default]
    Ghost,
    /// The distribution's.
    Logo,
    None,
}

/// What a prompt shrinks to once its command runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Past {
    #[default]
    Arrow,
    Dot,
    Time,
    None,
}

pub const LAYOUT: &[(&str, Layout)] = &[
    ("classic", Layout::Classic),
    ("side", Layout::Side),
    ("above", Layout::Above),
    ("below", Layout::Below),
];

pub const PIECES: &[(&str, Piece)] = &[
    ("result", Piece::Result),
    ("machine", Piece::Machine),
    ("dir", Piece::Dir),
    ("git", Piece::Git),
    ("vpn", Piece::Vpn),
    ("target", Piece::Target),
];

pub const MARK: &[(&str, Mark)] = &[
    ("ghost", Mark::Ghost),
    ("logo", Mark::Logo),
    ("none", Mark::None),
];

pub const PAST: &[(&str, Past)] = &[
    ("arrow", Past::Arrow),
    ("dot", Past::Dot),
    ("time", Past::Time),
    ("none", Past::None),
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prompt {
    pub layout: Layout,
    /// The ones that are there, in this order.
    pub pieces: Vec<Piece>,
    pub mark: Mark,
    pub past: Past,
    /// An empty line before the prompt.
    pub spacing: bool,
    /// Seconds from which a command took long enough to say it.
    pub slow: u32,
}

impl Default for Prompt {
    fn default() -> Self {
        Self {
            layout: Layout::default(),
            pieces: PIECES.iter().map(|p| p.1).collect(),
            mark: Mark::default(),
            past: Past::default(),
            spacing: true,
            slow: 10,
        }
    }
}

impl Section for Prompt {
    fn read(keys: &mut Reader<'_>, last: &Self) -> Self {
        let own = Self::default();
        Self {
            layout: keys.name("layout", LAYOUT, last.layout),
            pieces: keys.names("pieces", PIECES, &own.pieces, &last.pieces),
            mark: keys.name("mark", MARK, last.mark),
            past: keys.name("past", PAST, last.past),
            spacing: keys.bool("spacing", own.spacing, last.spacing),
            slow: keys.number("slow", own.slow, last.slow),
        }
    }

    fn write(&self, before: &Self, root: &mut Table) {
        set_name(root, "layout", LAYOUT, self.layout, before.layout);
        if self.pieces != before.pieces {
            let names = self.pieces.iter().filter_map(|piece| {
                let found = PIECES.iter().find(|p| p.1 == *piece);
                found.map(|p| p.0)
            });
            set(root, "pieces", names.collect::<Array>());
        }
        set_name(root, "mark", MARK, self.mark, before.mark);
        set_name(root, "past", PAST, self.past, before.past);
        if self.spacing != before.spacing {
            set(root, "spacing", self.spacing);
        }
        if self.slow != before.slow {
            set(root, "slow", i64::from(self.slow));
        }
    }
}
