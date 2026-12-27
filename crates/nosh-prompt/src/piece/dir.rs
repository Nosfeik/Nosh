//! The folder. What is not an anchor is shortened from the left, to the least
//! that tells it from the ones beside it; then only the last one is left. The
//! settings can ask for another way.

use super::{Does, Group, Icon, Kind, Opt, State, Takes, Tones};
use crate::draw::{MINE, Pen, QUIET, Room, Spot};
use crate::facts::{Part, Place};
use crate::text::{Ink, Text, middle, width};
use nosh_config::Token;
use nosh_config::section::Piece;
use nosh_config::section::piece::Side;
use nosh_config::section::shape::Rows;
use std::borrow::Cow;

pub const KIND: Kind = Kind {
    title: ["Carpeta", "Folder"],
    group: Group::Shell,
    does: Does::Draw(draw),
    icon: OPEN,
    tones: Tones::new(Token::Mine),
    side: Side::Left,
    turn: 30,
    row: Some(55),
    word: ["en", "in"],
    options: &[
        Opt::new(
            "cut",
            ["Recorte", "Shortening"],
            // Only without room, always to the least, the last ones, without
            // the middle of each, never.
            Takes::Names(&["auto", "unique", "last", "middle", "none"]),
            "auto",
        ),
        Opt::new("folders", ["Últimas", "Last ones"], Takes::Number(9), "2"),
        Opt::new(
            "start",
            ["Desde", "From"],
            Takes::Names(&["home", "project"]),
            "home",
        ),
        Opt::new(
            "anchors",
            ["Proyectos completos", "Whole projects"],
            Takes::Flag,
            "true",
        ),
        Opt::new(
            "links",
            ["Enlaces", "Links"],
            Takes::Names(&["plain", "mark", "real"]),
            "plain",
        ),
    ],
    sample: "~/olmeca/scans",
    ..Kind::NEW
};

const OPEN: Icon = Icon::new("\u{f07c}").needed();
const HOME: Icon = Icon::new("\u{f015}").plain("⌂", "").needed();
const LOCKED: Icon = Icon::new("\u{f023}").plain("⊘", "").needed();
const GONE: Icon = Icon::new("\u{f127}").plain("×", "x").needed();
const LINK: Icon = Icon::new("\u{f0c1}").plain("↪", "->").needed();

/// A path this long is left whole in a narrow terminal.
const SHORT: usize = 12;
/// A name is not left in fewer cells when its middle goes.
const MIDDLE: usize = 8;

/// An option of a piece that draws itself, or its usual value.
pub(super) fn option<'a>(pen: &Pen<'a>, piece: Piece, name: &str) -> &'a str {
    let option = super::kind(piece).options.iter().find(|o| o.name == name);
    let Some(option) = option else {
        debug_assert!(false, "{name} is not in `options`");
        return "";
    };
    let said = pen.config.of(piece).and_then(|own| own.get(name));
    said.filter(|text| option.accepts(text))
        .unwrap_or(option.usual)
}

fn draw(pen: &Pen<'_>, room: Room) -> (State, Text) {
    let marks = option(pen, Piece::Dir, "links") == "mark";
    let (state, icon) = match &pen.facts.folder.place {
        Place::Home => (State::Normal, HOME),
        Place::Locked | Place::Linked { locked: true, .. } => (State::Normal, LOCKED),
        Place::Gone => (State::Attention, GONE),
        Place::Linked { .. } if marks => (State::Normal, LINK),
        Place::Linked { .. } | Place::Open => (State::Normal, OPEN),
    };
    let mut line = pen.icon(Piece::Dir, icon, MINE);
    line.add(path(pen, room));
    (state, line)
}

fn path(pen: &Pen<'_>, Room { spot, short }: Room) -> Text {
    let most = match spot {
        Spot::Before(free) => free,
        Spot::Row if pen.shape.rows == Rows::Below => 30,
        Spot::Beside | Spot::Row => 26,
    };
    let parts = &*parts(pen);
    if short {
        return last(pen, parts, most);
    }
    let way = option(pen, Piece::Dir, "cut");
    let first = cut(pen, parts, way);
    let little = pen.narrow() && cells(&first) > SHORT;
    if way == "none" && !little {
        // It loses folders only when the line has no room.
        return folders(pen, &first);
    }
    if let Spot::Before(_) = spot {
        // The line sees to it that it fits.
        if little {
            return last(pen, parts, usize::MAX);
        }
        return folders(pen, &shorten(first, most));
    }
    let shown = shorten(first, most);
    let cells = cells(&shown);
    if cells > most || (pen.narrow() && cells > SHORT) {
        return last(pen, parts, most);
    }
    folders(pen, &shown)
}

/// The folders to speak of, with what the settings change of them.
fn parts<'a>(pen: &Pen<'a>) -> Cow<'a, [Part]> {
    let folder = &pen.facts.folder;
    let mut parts = match &folder.place {
        Place::Linked { real, .. } if option(pen, Piece::Dir, "links") == "real" => {
            Cow::Borrowed(&real[..])
        }
        _ => Cow::Borrowed(&folder.parts[..]),
    };
    if option(pen, Piece::Dir, "start") == "project" {
        let inner = 1..parts.len().saturating_sub(1);
        let project = inner.clone().find(|at| parts[*at].anchor);
        // The last one is always an anchor: git knows if it is a project too.
        let project = project.or_else(|| pen.facts.git.as_ref().map(|_| inner.end));
        if let Some(at) = project.filter(|at| (1..parts.len()).contains(at)) {
            parts = Cow::Owned(parts[at..].to_vec());
        }
    }
    if option(pen, Piece::Dir, "anchors") == "false" && parts.len() > 2 {
        let inner = 1..parts.len() - 1;
        for part in &mut parts.to_mut()[inner] {
            // What tells an anchor from its neighbors was not asked for: its
            // first letters are enough.
            if part.anchor {
                part.anchor = false;
                let few = usize::from(part.name.starts_with('.')) + 3;
                let short: String = part.name.chars().take(few).collect();
                part.short = Some(short).filter(|s| s.len() < part.name.len());
            }
        }
    }
    parts
}

/// The path as it is wanted, before anybody asks whether it fits.
fn cut<'a>(pen: &Pen<'_>, parts: &'a [Part], way: &str) -> Vec<Shown<'a>> {
    let whole = parts.iter().map(Shown::whole);
    match way {
        "unique" => whole.map(Shown::shortest).collect(),
        "middle" => whole
            .map(|mut shown| {
                if !shown.part.anchor && width(&shown.name) > MIDDLE {
                    shown.name = middle(&shown.name, MIDDLE).into();
                }
                shown
            })
            .collect(),
        "last" => {
            let own = option(pen, Piece::Dir, "folders").parse().unwrap_or(2);
            let count: usize = own.max(1);
            // `~` alone in place of the sign would take less.
            let skip = parts.len().saturating_sub(count);
            if skip <= 1 {
                return whole.collect();
            }
            const REST: &Part = &Part {
                name: String::new(),
                short: None,
                anchor: false,
            };
            let rest = Shown {
                part: REST,
                name: "…".into(),
            };
            std::iter::once(rest).chain(whole.skip(skip)).collect()
        }
        _ => whole.collect(),
    }
}

/// The path, shortened from the left until it fits in `most` cells.
fn shorten(mut shown: Vec<Shown<'_>>, most: usize) -> Vec<Shown<'_>> {
    for at in 0..shown.len() {
        if cells(&shown) <= most {
            break;
        }
        shown[at] = shown[at].clone().shortest();
    }
    shown
}

/// The last folder, without its middle if it is too long.
fn last(pen: &Pen<'_>, parts: &[Part], most: usize) -> Text {
    let last = parts.last().map(Shown::whole);
    match last {
        Some(shown) if width(&shown.name) > most => {
            pen.text(&middle(&shown.name, most), Ink::new(Token::Anchor))
        }
        shown => folders(pen, shown.as_slice()),
    }
}

fn folders(pen: &Pen<'_>, parts: &[Shown<'_>]) -> Text {
    let mut line = Text::default();
    for (at, shown) in parts.iter().enumerate() {
        if at > 0 {
            line.add(pen.text("/", MINE));
        }
        let ink = if shown.part.name.is_empty() && !shown.name.is_empty() {
            QUIET
        } else if shown.name != shown.part.name {
            Ink::new(Token::Short)
        } else if shown.part.anchor {
            Ink::new(Token::Anchor)
        } else {
            MINE
        };
        line.add(pen.text(&shown.name, ink));
    }
    line
}

/// A folder and as much of its name as is shown.
#[derive(Clone)]
struct Shown<'a> {
    part: &'a Part,
    name: Cow<'a, str>,
}

impl<'a> Shown<'a> {
    fn whole(part: &'a Part) -> Self {
        Self {
            part,
            name: part.name.as_str().into(),
        }
    }

    fn shortest(self) -> Self {
        match &self.part.short {
            Some(short) if short.len() < self.name.len() => Self {
                name: short.as_str().into(),
                ..self
            },
            _ => self,
        }
    }
}

fn cells(parts: &[Shown<'_>]) -> usize {
    let names: usize = parts.iter().map(|p| width(&p.name)).sum();
    names + parts.len().saturating_sub(1)
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::facts::{Folder, Git, Head};
    use crate::{Canvas, Facts, draw};
    use nosh_config::section::Layout;
    use nosh_config::{Config, Depth, Mode, Theme};

    /// A prompt with one piece and some of its settings (`name=value`), as it
    /// is read: what is before the command, and all of the right side.
    pub fn alone(piece: Piece, facts: &Facts, own: &[&str], columns: usize) -> [String; 2] {
        let mut config = Config::default();
        config.prompt.layout = Layout::Classic;
        config.prompt.pieces = vec![piece];
        let said = config.prompt.own.entry(piece).or_default();
        for pair in own {
            let (name, value) = pair.split_once('=').unwrap();
            said.set(name, Some(value));
        }
        let theme = Theme::new(&config, Mode::Dark, Depth::True);
        let canvas = Canvas {
            columns,
            ..Canvas::default()
        };
        let drawn = draw(facts, &config, &theme, &canvas);
        let right = drawn.right.first().map(Text::plain).unwrap_or_default();
        [drawn.left.plain(), right]
    }

    /// `~/clients/[olmeca]/exploits/web`: the ones in brackets are anchors.
    fn parts(path: &str) -> Vec<Part> {
        let names: Vec<&str> = path.split('/').collect();
        let one = |(at, name): (usize, &&str)| {
            let project = name.starts_with('[');
            let anchor = project || at == 0 || at + 1 == names.len();
            Part {
                name: name.trim_matches(['[', ']']).to_owned(),
                short: (!anchor).then(|| name.chars().take(1).collect()),
                anchor,
            }
        };
        names.iter().enumerate().map(one).collect()
    }

    fn says(path: &str, place: Place, own: &[&str], columns: usize) -> String {
        let parts = parts(path);
        let facts = Facts {
            folder: Folder { parts, place },
            ..Facts::default()
        };
        let [left, _] = alone(Piece::Dir, &facts, own, columns);
        let from = left.find(|c: char| "\u{f07c}\u{f015}\u{f023}\u{f127}\u{f0c1}".contains(c));
        left[from.unwrap()..].trim_end_matches(" ❯ ").to_owned()
    }

    #[test]
    fn every_way_to_shorten() {
        const LONG: &str = "~/clients/[olmeca]/exploits/webapplication/src";
        for (own, text) in [
            (&[][..], LONG.replace(['[', ']'], "")),
            (&["cut=unique"], "~/c/olmeca/e/w/src".into()),
            (&["cut=unique", "anchors=false"], "~/c/olm/e/w/src".into()),
            (&["cut=last"], "…/webapplication/src".into()),
            (
                &["cut=last", "folders=3"],
                "…/exploits/webapplication/src".into(),
            ),
            (&["cut=last", "folders=0"], "…/src".into()),
            (
                &["cut=middle"],
                "~/clients/olmeca/exploits/weba…ion/src".into(),
            ),
            (
                &["start=project"],
                "olmeca/exploits/webapplication/src".into(),
            ),
            (&["start=project", "cut=unique"], "olmeca/e/w/src".into()),
            // One that does not exist is as if nobody said it.
            (&["cut=plaid"], LONG.replace(['[', ']'], "")),
        ] {
            let said = says(LONG, Place::Open, own, 160);
            assert_eq!(said, format!("\u{f07c} {text}"), "{own:?}");
        }
        // The same path, without room for all of it.
        assert_eq!(
            says(LONG, Place::Open, &[], 60),
            "\u{f07c} ~/c/olmeca/e/w/src"
        );
        let whole = says(LONG, Place::Open, &["cut=none"], 80);
        assert_eq!(whole, format!("\u{f07c} {}", LONG.replace(['[', ']'], "")));
        // Nothing is before it to be cut.
        for path in ["~", "~/a", "~/a/b"] {
            let said = says(path, Place::Open, &["cut=last"], 80);
            assert_eq!(said, format!("\u{f07c} {path}"));
        }
    }

    #[test]
    fn from_the_project_where_it_is_one() {
        let facts = |git: bool| Facts {
            folder: Folder {
                parts: parts("~/Dev/nosh"),
                place: Place::Open,
            },
            git: git.then(|| Git {
                head: Head::Branch("main".to_owned()),
                changes: Default::default(),
                stale: false,
            }),
            ..Facts::default()
        };
        let says = |git| alone(Piece::Dir, &facts(git), &["start=project"], 80)[0].clone();
        assert!(says(true).contains("\u{f07c} nosh "), "{}", says(true));
        assert!(says(false).contains("~/Dev/nosh"), "{}", says(false));
    }

    #[test]
    fn what_goes_before_it() {
        let link = |locked| Place::Linked {
            locked,
            real: parts("/srv/clients/olmeca"),
        };
        for (place, own, text) in [
            (Place::Home, &[][..], "\u{f015} ~/now"),
            (Place::Locked, &[], "\u{f023} ~/now"),
            (Place::Gone, &[], "\u{f127} ~/now"),
            (link(false), &[], "\u{f07c} ~/now"),
            (link(true), &["links=mark"], "\u{f023} ~/now"),
            (link(false), &["links=mark"], "\u{f0c1} ~/now"),
            (link(false), &["links=real"], "\u{f07c} /srv/clients/olmeca"),
        ] {
            assert_eq!(says("~/now", place.clone(), own, 80), text, "{place:?}");
        }
    }
}
