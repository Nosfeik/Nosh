//! The prompt: what it says (`pieces`, `slow`, `[piece.<name>]`), and how it
//! is drawn (`layout` and what changes of it, `mark`, `past`, `keep`,
//! `spacing`, `charset`, `joint-color`, `sign-color`, `sign-root`). What each one means is in `nosh-prompt`, which draws
//! it.

use super::piece::{self, Lists, Own, Owns, PIECES, Piece, Show, Side};
use super::shape::{self, CHARSET, Charset, KEEP, Keep, LAYOUT, Layout, Reshape, Shape};
use super::typed::Typed;
use super::{INVALID, Reader, Section, set, set_name};
use crate::Style;
use toml_edit::{Array, Table};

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
    /// What is different from the layout's own shape.
    pub reshape: Reshape,
    /// `joint-color = `: the style of what goes between two pieces, as the
    /// ones of `[styles]`. `None`: its own.
    pub joint_color: Option<String>,
    /// `sign-color = `: the one of the sign before the command, until a
    /// command fails.
    pub sign_color: Option<String>,
    /// `sign-root = `: the sign for root, which without it is `#`.
    pub sign_root: Option<Typed>,
    /// The ones that are there, in this order.
    pub pieces: Vec<Piece>,
    /// The ones that have been given a side by hand.
    pub lists: Lists,
    /// What is said of each one.
    pub own: Owns,
    pub mark: Mark,
    pub past: Past,
    pub keep: Keep,
    /// An empty line before the prompt.
    pub spacing: bool,
    /// Seconds from which a command took long enough to say it.
    pub slow: u32,
    pub charset: Charset,
}

impl Default for Prompt {
    fn default() -> Self {
        Self {
            layout: Layout::default(),
            reshape: Reshape::default(),
            joint_color: None,
            sign_color: None,
            sign_root: None,
            pieces: Piece::USUAL.to_vec(),
            lists: Lists::default(),
            own: Owns::new(),
            mark: Mark::default(),
            past: Past::default(),
            keep: Keep::default(),
            spacing: true,
            slow: 10,
            charset: Charset::default(),
        }
    }
}

impl Prompt {
    /// Another layout, as it is: what was changed of the one before is not of
    /// this one.
    pub fn take(&mut self, layout: Layout) {
        if self.layout != layout {
            self.layout = layout;
            self.reshape = Reshape::default();
        }
    }

    /// The layout with what the settings change of it.
    pub fn shape(&self) -> Shape {
        self.reshape.over(self.layout.shape())
    }

    /// What the settings say of a piece.
    pub fn of(&self, piece: Piece) -> Option<&Own> {
        self.own.get(&piece)
    }

    /// The side somebody has given to a piece: in a list, or in its own table.
    pub fn side(&self, piece: Piece) -> Option<Side> {
        self.lists
            .side(piece)
            .or_else(|| self.of(piece).and_then(Own::side))
    }

    /// Every piece that is there, in order: first the ones of `left` and
    /// `right`, then the ones of `pieces` that are in no list, and next to the
    /// command the ones of `before` and `beside`.
    pub fn wanted(&self) -> Vec<Piece> {
        let of = |side| self.lists.get(side).unwrap_or_default().iter().copied();
        let loose = |p: &Piece| self.lists.side(*p).is_none();
        let mut all: Vec<Piece> = Vec::with_capacity(self.pieces.len());
        for piece in of(Side::Left)
            .chain(of(Side::Right))
            .chain(self.pieces.iter().copied().filter(loose))
            .chain(of(Side::Before))
            .chain(of(Side::Beside))
        {
            if !all.contains(&piece) {
                all.push(piece);
            }
        }
        all
    }

    /// Whether a piece is wanted also when it has nothing special to say.
    pub fn always(&self, piece: Piece) -> bool {
        self.of(piece).and_then(Own::show) == Some(Show::Always)
    }
}

/// `joint-color` and its brothers: `"auto"` is as if nobody had said it.
fn color(keys: &mut Reader<'_>, key: &str, last: &Option<String>) -> Option<String> {
    keys.get_or_say(key, None, last, |value| {
        match value.as_str().ok_or(Style::INVALID)? {
            "auto" => Ok(None),
            text if Style::valid(text) => Ok(Some(text.to_owned())),
            _ => Err(Style::INVALID),
        }
    })
}

fn sign_root(keys: &mut Reader<'_>, last: &Option<Typed>) -> Option<Typed> {
    keys.get_or_say("sign-root", None, last, |value| {
        match value.as_str().ok_or(INVALID)? {
            "auto" => Ok(None),
            text => Typed::new(text).map(Some),
        }
    })
}

impl Section for Prompt {
    fn read(keys: &mut Reader<'_>, last: &Self) -> Self {
        let own = Self::default();
        Self {
            layout: keys.name("layout", LAYOUT, last.layout),
            reshape: Reshape::read(keys, &last.reshape),
            joint_color: color(keys, "joint-color", &last.joint_color),
            sign_color: color(keys, "sign-color", &last.sign_color),
            sign_root: sign_root(keys, &last.sign_root),
            pieces: keys.names("pieces", PIECES, &own.pieces, &last.pieces),
            lists: Lists::read(keys, &last.lists),
            own: piece::read(keys, &last.own),
            mark: keys.name("mark", MARK, last.mark),
            past: keys.name("past", PAST, last.past),
            keep: keys.name("keep", KEEP, last.keep),
            spacing: keys.bool("spacing", own.spacing, last.spacing),
            slow: keys.number("slow", own.slow, last.slow),
            charset: keys.name("charset", CHARSET, last.charset),
        }
    }

    fn write(&self, before: &Self, root: &mut Table) {
        set_name(root, "layout", LAYOUT, self.layout, before.layout);
        self.reshape.write(&before.reshape, root);
        let typed = |sign: &Option<Typed>| sign.map(|text| text.as_str().to_owned());
        for (key, now, was) in [
            (
                "joint-color",
                self.joint_color.clone(),
                before.joint_color.clone(),
            ),
            (
                "sign-color",
                self.sign_color.clone(),
                before.sign_color.clone(),
            ),
            (
                "sign-root",
                typed(&self.sign_root),
                typed(&before.sign_root),
            ),
        ] {
            if now != was {
                set(root, key, now.as_deref().unwrap_or("auto"));
            }
        }
        if self.pieces != before.pieces {
            let names = self.pieces.iter().map(|piece| piece.name());
            set(root, "pieces", names.collect::<Array>());
        }
        self.lists.write(&before.lists, root);
        set_name(root, "mark", MARK, self.mark, before.mark);
        set_name(root, "past", PAST, self.past, before.past);
        if self.spacing != before.spacing {
            set(root, "spacing", self.spacing);
        }
        if self.slow != before.slow {
            set(root, "slow", i64::from(self.slow));
        }
        shape::write_names(
            root,
            (self.charset, before.charset),
            (self.keep, before.keep),
        );
        piece::write(root, &self.own, &before.own);
    }
}

#[cfg(test)]
mod tests {
    use super::super::shape::{Fill, Joint, Rows, Sign};
    use super::*;
    use crate::File;
    use std::path::Path;

    fn file(text: &str) -> File {
        File::of(Path::new("/nowhere/config.toml"), text).unwrap()
    }

    #[test]
    fn a_layout_and_what_changes_of_it() {
        let mut file = file("layout = \"above\"\njoint = \"slant\" # mine\nsign = \"arrow\"\n");
        assert_eq!(file.problems(), []);
        let shape = file.config().prompt.shape();
        assert_eq!((shape.rows, shape.fill), (Rows::Above, Fill::Band));
        assert_eq!((shape.joint, shape.sign), (Joint::Slant, Sign::Arrow));
        file.choose(|c| c.prompt.take(Layout::Islands));
        // The one with a comment stays, and says that it is the layout's.
        assert_eq!(
            file.text(),
            "layout = \"islands\"\njoint = \"auto\" # mine\n"
        );
        assert_eq!(file.config().prompt.shape(), Layout::Islands.shape());
    }

    #[test]
    fn a_list_for_each_side() {
        use Piece::{Dir, Git, Machine, Result, Target, Vpn};
        let mut file = file("left = [\"dir\", \"vpn\"]\n");
        let prompt = &file.config().prompt;
        assert_eq!(prompt.wanted(), [Dir, Vpn, Result, Machine, Git, Target]);
        assert_eq!(prompt.side(Vpn), Some(Side::Left));
        assert_eq!(prompt.side(Target), None);
        // The list goes over what the piece says of itself.
        file.choose(|c| {
            c.prompt
                .own
                .entry(Vpn)
                .or_default()
                .set("side", Some("right"));
            c.prompt.lists.set(Side::Right, Some(vec![Target]));
        });
        assert_eq!(file.config().prompt.side(Vpn), Some(Side::Left));
        assert!(
            file.text().contains("right = [\"target\"]\n"),
            "{}",
            file.text()
        );
        file.choose(|c| c.prompt.lists = Lists::default());
        assert!(!file.text().contains("left") && !file.text().contains("target"));
        assert_eq!(file.config().prompt.side(Vpn), Some(Side::Right));
    }

    #[test]
    fn a_config_of_before_says_the_same() {
        let old = "mark = \"logo\"\naccent = \"blue\"\nlayout = \"classic\"\n";
        let file = file(old);
        let want = Prompt {
            mark: Mark::Logo,
            ..Prompt::default()
        };
        assert_eq!(file.config().prompt, want);
        assert_eq!(want.pieces.len(), 6);
    }

    #[test]
    fn what_is_wrong_of_the_shape_is_told() {
        let file = file("fill = \"plaid\"\ncharset = \"utf\"\nkeep = \"moved\"\n");
        let said: Vec<String> = file.problems().iter().map(ToString::to_string).collect();
        assert_eq!(
            said,
            ["1: fill: valor inválido", "2: charset: valor inválido"]
        );
        assert_eq!(file.config().prompt.keep, Keep::Moved);
    }
}
