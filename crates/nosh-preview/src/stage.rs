//! The prompt as it is edited by hand: drawn by the engine of the shell, and
//! where each piece of it ended up.

use crate::menu;
use crate::preview::Preview;
use crate::scenes;
use nosh_config::section::piece::Lists;
use nosh_config::section::shape::{Fill, Frame, Icons, Rows, Sides, Sign};
use nosh_config::section::{Mark, Piece};
use nosh_config::{Color, Config, Style, Token};
use nosh_prompt::Facts;
use nosh_prompt::facts::{Changes, Folder, Head, Part, Place, Tunnel};
use nosh_prompt::text::Text;
use std::ops::Range;

/// What is written in it, with something of everything a line can have.
pub const SAMPLE: &str = "nmap -sV $TARGET";

/// A row of the prompt.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Row {
    /// With escape sequences.
    pub text: String,
    /// The cells of each piece in it, from left to right.
    pub pieces: Vec<(Piece, Range<usize>)>,
    /// Where the command starts, in the row that has it.
    pub command: Option<usize>,
}

/// What two pieces look like together, and which of it is worth looking at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pair {
    /// What goes between them, or behind them.
    Plain,
    Icons,
    Words,
}

impl Preview {
    /// The prompt with everything that is on saying something, `typed` after it,
    /// and where each piece is.
    pub fn stage(&self, typed: &str) -> Vec<Row> {
        self.stage_as(typed, false)
    }

    /// The same, as root.
    pub fn stage_as(&self, typed: &str, root: bool) -> Vec<Row> {
        let mut facts = scenes::dressed(&speaking(&self.config), &self.config);
        facts.root = root;
        let (rows, (row, column), places) = self.written(&facts, typed);
        let mut all: Vec<Row> = rows
            .into_iter()
            .enumerate()
            .map(|(n, text)| Row {
                text,
                pieces: Vec::new(),
                command: (n == row).then_some(column),
            })
            .collect();
        for place in places {
            if let Some(row) = all.get_mut(place.row) {
                row.pieces.push((place.piece, place.cells));
            }
        }
        for row in &mut all {
            row.pieces.sort_by_key(|(_, cells)| cells.start);
        }
        all
    }

    /// With one side having only one piece at most, nothing goes between two.
    /// The settings with one more beside it, for what goes there to be seen,
    /// and which one it is. Nothing, when there are two already.
    pub fn with_company(&self) -> Option<(Config, Piece)> {
        let sides = menu::sides(&self.config);
        if sides.iter().any(|side| side.len() > 1) {
            return None;
        }
        let wanted = self.config.prompt.wanted();
        let guest = [Piece::Git, Piece::Dir].into_iter();
        let guest = guest.into_iter().find(|p| !wanted.contains(p))?;
        // Where somebody is, and at the left if nobody is anywhere.
        let side = sides.iter().position(|side| !side.is_empty()).unwrap_or(0);
        let to = (side, usize::MAX);
        Some((menu::put(&self.config, guest, Some(to)), guest))
    }

    /// Two short pieces together, for what goes between them and behind them.
    pub fn pair(&self, what: Pair) -> String {
        // The drawing of the folder is there with a few, and the one of the
        // target only with many.
        let second = if what == Pair::Icons {
            Piece::Target
        } else {
            Piece::Git
        };
        let small = self.with(|c| {
            c.prompt.own.clear();
            c.prompt.lists = Lists::default();
            c.prompt.pieces = vec![Piece::Dir, second];
            c.prompt.mark = Mark::None;
            if what != Pair::Plain {
                c.prompt.reshape.fill = Some(Fill::None);
            }
            let shape = &mut c.prompt.reshape;
            shape.rows = Some(Rows::One);
            shape.sides = Some(Sides::Left);
            shape.frame = Some(Frame::None);
            if what != Pair::Icons {
                shape.icons = Some(Icons::None);
            }
            if what != Pair::Words {
                shape.words = Some(false);
            }
            // With `❯`, no mark has to take its place.
            shape.sign = Some(Sign::Arrow);
        });
        let mut facts = scenes::together();
        facts.target = facts.target.filter(|_| what == Pair::Icons);
        facts.tunnel = Tunnel::None;
        facts.folder = Folder {
            parts: vec![Part {
                name: "~".to_owned(),
                short: None,
                anchor: true,
            }],
            place: Place::Open,
        };
        if let Some(git) = &mut facts.git {
            git.head = Head::Branch("git".to_owned());
            git.changes = Changes::default();
        }
        // Without the sign and the blank before it, which are not what is
        // being told.
        let whole = small.drawn(&facts).ansi(&small.theme);
        let text: Vec<char> = plain(&whole).chars().collect();
        let sign = text.iter().rposition(|c| matches!(c, '❯' | '>'));
        let end = sign.unwrap_or(text.len()).saturating_sub(1);
        crate::preview::cut(&whole, 0, end)
    }

    /// The mark the prompt starts with, alone.
    pub fn start(&self) -> String {
        let alone = self.with(|c| {
            c.prompt.lists = Lists::default();
            c.prompt.pieces = Vec::new();
            c.prompt.reshape.sign = Some(Sign::None);
            c.prompt.reshape.rows = Some(Rows::One);
            c.prompt.reshape.frame = Some(Frame::None);
        });
        let left = alone.drawn(&Facts::default());
        crate::preview::cut(&left.ansi(&alone.theme), 0, 1)
    }

    /// The rows of a whole prompt in so many columns, with only a folder, a
    /// branch and a target: what tells a look from another.
    pub fn look(&self, columns: usize) -> Vec<String> {
        let small = self.with(|c| {
            c.prompt.own.clear();
            c.prompt.lists = Lists::default();
            c.prompt.pieces = vec![Piece::Dir, Piece::Git];
        });
        let mut facts = scenes::together();
        (facts.target, facts.tunnel) = (None, Tunnel::None);
        small.wide(columns).written(&facts, "ls").0
    }

    /// Whether a piece of the prompt has its drawing when nobody has said a
    /// thing about it.
    pub fn has_icon(&self, piece: Piece) -> bool {
        let sign = nosh_prompt::piece::kind(piece).icon;
        let sign = sign.of(self.config.prompt.charset, self.canvas.english);
        let plain_one = self.with(|c| {
            if let Some(own) = c.prompt.own.get_mut(&piece) {
                own.set("icon", None);
            }
        });
        let rows = plain_one.stage("");
        let mine = rows.iter().find_map(|row| {
            let cells = row.pieces.iter().find(|p| p.0 == piece)?.1.clone();
            let all = plain(&row.text);
            let mine = all.chars().skip(cells.start).take(cells.len());
            Some(mine.collect::<String>())
        });
        !sign.is_empty() && mine.is_some_and(|text| text.contains(sign))
    }

    fn drawn(&self, facts: &Facts) -> Text {
        nosh_prompt::draw(facts, &self.config, &self.theme, &self.canvas).left
    }

    /// The color a piece has when nobody says another.
    pub fn own_color(&self, piece: Piece) -> Color {
        self.color(nosh_prompt::piece::kind(piece).tones.normal)
    }

    /// The color of a style, for a sample of it.
    pub fn style_color(&self, style: &str) -> Color {
        let style = Style::parse(style, &self.theme.palette).unwrap_or_default();
        match style.fg {
            Color::Default => self.color(Token::Text),
            color => color.at(self.theme.depth),
        }
    }
}

/// The facts for everything that is on to be seen: what it says, if it is only
/// there sometimes, is one of those times.
fn speaking(config: &Config) -> Facts {
    let on = |piece| config.prompt.wanted().contains(&piece);
    let mut full = scenes::full();
    let dir = config.prompt.of(Piece::Dir);
    if dir.is_some_and(|own| own.get("cut").is_some()) {
        full = scenes::cuttable(full);
    }
    Facts {
        container: full.container.clone().filter(|_| on(Piece::Machine)),
        failed: full.failed.filter(|_| on(Piece::Result)),
        took: full.took.filter(|_| on(Piece::Took)),
        ..full
    }
}

/// Without the escape sequences.
pub(crate) fn plain(row: &str) -> String {
    let mut parts = row.split('\x1b');
    let first = parts.next().unwrap_or_default().to_owned();
    parts.fold(first, |all, part| {
        all + part.split_once('m').map_or("", |p| p.1)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use nosh_config::describe;
    use nosh_config::section::Layout;
    use nosh_config::section::piece::{PIECES, Side};
    use nosh_config::{Depth, Mode};
    use nosh_prompt::Canvas;

    fn preview(change: impl FnOnce(&mut Config)) -> Preview {
        let canvas = Canvas {
            columns: 110,
            sample: true,
            ..Canvas::default()
        };
        let mut config = Config::default();
        config.prompt.lists.set(Side::Left, Some(vec![Piece::Dir]));
        config.prompt.lists.set(Side::Right, Some(Vec::new()));
        config.prompt.pieces = vec![Piece::Dir];
        change(&mut config);
        Preview::new(&config, Mode::Dark, Depth::True, canvas)
    }

    fn said(rows: &[Row], piece: Piece) -> Option<String> {
        rows.iter().find_map(|row| {
            let cells = row.pieces.iter().find(|p| p.0 == piece)?.1.clone();
            let all: Vec<char> = plain(&row.text).chars().collect();
            Some(all[cells].iter().collect())
        })
    }

    #[test]
    fn each_piece_is_where_it_is_drawn() {
        let taken = |config: &mut Config| {
            for (piece, at) in [(Piece::Vpn, (0, 1)), (Piece::Target, (1, 0))] {
                *config = menu::put(config, piece, Some(at));
            }
        };
        for layout in nosh_config::section::shape::LAYOUT {
            let rows = preview(|c| {
                taken(c);
                c.prompt.take(layout.1);
            })
            .stage("");
            for (piece, text) in [
                (Piece::Dir, "olmeca/scans"),
                (Piece::Vpn, "10.10.14.7"),
                (Piece::Target, "10.10.11.42"),
            ] {
                let said = said(&rows, piece).unwrap_or_default();
                assert!(said.contains(text), "{}: {piece:?}: {said:?}", layout.0);
            }
        }
        let command = preview(taken).stage("ls");
        let row = command.iter().find(|r| r.command.is_some()).unwrap();
        let all: String = plain(&row.text)
            .chars()
            .skip(row.command.unwrap())
            .collect();
        assert!(all.starts_with("ls "), "{all:?}");
    }

    /// What is turned on is seen, whatever it is.
    #[test]
    fn every_piece_is_there_when_it_is_on() {
        for (name, piece) in PIECES {
            let on = |c: &mut Config| {
                if *piece != Piece::Dir {
                    let home = menu::home(c, *piece);
                    *c = menu::put(c, *piece, Some(home));
                }
            };
            let alone = preview(on);
            if !nosh_prompt::piece::lacks(&alone.config.prompt, *piece) {
                let rows = alone.stage("");
                assert!(said(&rows, *piece).is_some(), "{name}: {rows:?}");
                continue;
            }
            // One of its own: only what it is told, as in the shell.
            assert_eq!(said(&alone.stage(""), *piece), None, "{name}");
            let key = format!("piece.{name}.value");
            let told = preview(|c| {
                on(c);
                *c = describe::set(c, &key, "cliente").unwrap();
            });
            let says = said(&told.stage(""), *piece).unwrap();
            assert!(says.ends_with("cliente"), "{name}: {says}");
        }
    }

    /// A piece that is taken to the other side says the same there.
    #[test]
    fn a_piece_says_the_same_in_any_side() {
        for (name, piece) in PIECES.iter().filter(|p| p.1 != Piece::Dir) {
            for icons in ["none", "few", "many"] {
                let at = |side| {
                    let preview = preview(|c| {
                        *c = describe::set(c, "icons", icons).unwrap();
                        *c = menu::put(c, *piece, Some((side, 0)));
                    });
                    said(&preview.stage(""), *piece)
                };
                assert_eq!(at(0), at(1), "{name}, {icons}");
            }
        }
    }

    /// The mark and the sign have the color they were chosen with, though the
    /// result says that something went wrong, and the logo is the logo.
    #[test]
    fn an_error_in_the_sample_is_only_in_its_piece() {
        for (mark, sign) in [("ghost", "arrow"), ("logo", "$"), ("none", "❯")] {
            let with = |piece: Option<Piece>| {
                let preview = preview(|c| {
                    *c = describe::set(c, "mark", mark).unwrap();
                    *c = describe::set(c, "sign", sign).unwrap();
                    if let Some(piece) = piece {
                        *c = menu::put(c, piece, Some((1, 0)));
                    }
                });
                let row = preview.stage("").remove(0);
                let at = row.command.unwrap();
                let mut text = crate::preview::cut(&row.text, 0, at);
                // Colors of nothing go after the blank of the sign.
                text.truncate(text.rfind(' ').unwrap());
                text
            };
            assert_eq!(with(None), with(Some(Piece::Result)), "{mark} {sign}");
        }
        let logo = preview(|c| {
            *c = describe::set(c, "mark", "logo").unwrap();
            *c = menu::put(c, Piece::Machine, Some((0, 0)));
        });
        let row = logo.stage("").remove(0);
        assert!(plain(&row.text).starts_with(logo.canvas.logo), "{row:?}");
        assert!(row.pieces.iter().any(|p| p.0 == Piece::Machine));
    }

    /// Two backgrounds that touch are of two pieces, and no cell is of both.
    #[test]
    fn no_cell_is_of_two_pieces() {
        let ribbon = preview(|c| {
            *c = menu::put(c, Piece::Vpn, Some((0, 1)));
            *c = menu::put(c, Piece::Git, Some((0, 2)));
            c.prompt.take(Layout::Ribbon);
        });
        for row in ribbon.stage("") {
            for pair in row.pieces.windows(2) {
                assert!(pair[0].1.end <= pair[1].1.start, "{pair:?}");
            }
        }
    }

    #[test]
    fn what_goes_between_two_pieces_is_seen_alone() {
        let drawn = |joint: &str| {
            let preview = preview(|c| *c = describe::set(c, "joint", joint).unwrap());
            plain(&preview.pair(Pair::Plain))
        };
        assert_eq!(drawn("bar"), "~ │ git");
        assert_eq!(drawn("❯"), "~ ❯ git");
        assert_eq!(drawn("::"), "~ :: git");
        assert_eq!(drawn("dot"), "~ · git");
        assert_eq!(drawn("space"), "~ git");
    }

    /// One piece alone has nothing between it and another, and gets company.
    #[test]
    fn a_piece_alone_has_company() {
        let alone = preview(|_| ());
        let (config, guest) = alone.with_company().unwrap();
        assert_eq!(menu::sides(&config)[0], [Piece::Dir, guest]);
        let apart = preview(|c| *c = menu::put(c, Piece::Vpn, Some((1, 0))));
        assert!(apart.with_company().is_some(), "one at each side");
        let two = preview(|c| *c = menu::put(c, Piece::Vpn, Some((0, 1))));
        assert!(two.with_company().is_none());
    }
}
