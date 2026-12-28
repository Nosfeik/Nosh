//! What there is to choose in each place, and how each answer is seen: as what
//! it gives wherever that fits in a button, and by its name where it is the
//! terminal who shows it.
//!
//! A row never changes its place because of what is chosen in another: what a
//! button takes does not depend on what is drawn in it, and what is only there
//! sometimes goes at the end.

use crate::icons::Icon;
use crate::layout::{Look, Place};
use crate::look::{Tones, indexed};
use crate::terminal::{BLANK, Glyph, read};
use nosh_config::describe::{self, Part, Setting, Shown};
use nosh_config::section::Piece;
use nosh_config::section::shape::{Fill, Rows};
use nosh_config::{Color, Config, Mode, Rgb, Token};
use nosh_preview::menu::{self, Answer, CUTS, DIVIDERS, SIGNS, in_ours};
use nosh_preview::{Ask, Pair, Preview, What};
use nosh_prompt::piece::{Takes, kind};

/// A little drawing of how the lines of a prompt are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sketch {
    One,
    Above,
    Below,
    /// What holds two lines together.
    Loose,
    Left,
    Right,
    Both,
    Rail,
    Rule,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Face {
    Name(String),
    /// As the terminal draws it, in a row or in several.
    Drawn(Vec<Glyph>),
    Stack(Vec<Vec<Glyph>>),
    Icon(Icon),
    Sketch(Sketch),
    /// A color, and what it follows if it is not always the same.
    Hue(Rgb, Option<Icon>),
    /// The one of something, which has a name.
    Named(Rgb, String),
    Palette {
        name: String,
        ground: Rgb,
        letter: Rgb,
        colors: Vec<Rgb>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Control {
    pub ask: Ask,
    /// Empty: what it is can be seen.
    pub title: &'static str,
    pub look: Look,
    pub faces: Vec<Face>,
    /// It goes in the row of the one before.
    pub joined: bool,
    /// How long each button is, whatever is in it. 0: as long as its name.
    pub width: f32,
}

impl Control {
    fn new(ask: Ask, look: Look) -> Self {
        Self {
            title: "",
            look,
            faces: Vec::new(),
            joined: false,
            width: 0.0,
            ask,
        }
    }

    fn named(self, title: [&'static str; 2]) -> Self {
        Self {
            title: in_ours(title),
            ..self
        }
    }

    fn wide(self, width: f32) -> Self {
        Self { width, ..self }
    }

    /// With the rest as it is, the one it has is not seen: none is chosen, and
    /// choosing any brings what it needs (see `App::together`).
    fn unseen(mut self, unseen: bool) -> Self {
        if unseen {
            self.ask.now = None;
        }
        self
    }

    fn joined(self) -> Self {
        Self {
            joined: true,
            ..self
        }
    }

    /// Besides yes and no, it can be as the program has it by itself.
    fn three(&self) -> bool {
        self.ask.answers().len() == 3
    }

    /// For a switch: whether it is on. What a program does by itself is what it
    /// does now, on or off.
    pub fn on(&self) -> bool {
        match (self.three(), self.ask.now) {
            (true, Some(0) | None) => self.ask.key != "list-header",
            (true, now) => now == Some(1),
            (false, now) => now == Some(0),
        }
    }

    /// The answer a switch takes when it is pressed.
    pub fn other(&self) -> usize {
        usize::from(self.on()) + usize::from(self.three())
    }

    /// Whether it says something of its own, which can be taken back.
    pub fn said(&self) -> bool {
        self.three() && self.ask.now != Some(0)
    }
}

/// The looks one can start from: the few that are most unlike each other. The
/// rest are what the other choices give.
const STARTS: &[&str] = &["classic", "islands", "ribbon", "crypt"];

/// What a piece has at once; what is not here is one step away.
const MAIN: &[(Piece, &[&str])] = &[
    (Piece::Dir, &["cut"]),
    (Piece::Git, &["detail"]),
    (Piece::Time, &["seconds", "date"]),
    (Piece::Took, &["format"]),
    (Piece::Machine, &["says"]),
    (Piece::Text, &["value"]),
    (Piece::Text2, &["value"]),
    (Piece::Text3, &["value"]),
];

/// The three ways to write a folder that are told apart at a glance.
const CUT: &[&str] = &["auto", "unique", "last"];

/// The ones that can have nothing to say, and be there all the same.
const COMES_AND_GOES: &[Piece] = &[
    Piece::Battery,
    Piece::Docker,
    Piece::Jobs,
    Piece::Load,
    Piece::Machine,
    Piece::Result,
    Piece::Scope,
    Piece::Task,
    Piece::Terraform,
    Piece::Todo,
    Piece::Took,
    Piece::Vi,
];

/// What the settings, the colors and the terminal are now.
pub struct Maker<'a> {
    pub config: &'a Config,
    pub preview: &'a Preview,
    /// With other settings.
    pub with: &'a dyn Fn(&Config) -> Preview,
    pub system: Mode,
    pub tones: Tones,
}

/// What a place has: first what is seen at once, and then the detail. `tool`:
/// which of them, in the place of the tools.
pub fn of_place(maker: &Maker<'_>, place: Place, tool: usize) -> (Vec<Control>, usize) {
    match (place, tool) {
        (Place::Prompt, _) => prompt(maker),
        (Place::Colors, _) => colors(maker),
        (Place::Commands, _) => commands(maker),
        (Place::Tools, 0) => list(maker),
        (Place::Tools, _) => view(maker),
    }
}

/// The ones that are there, and how many of them are seen at once.
fn all(first: Vec<Option<Control>>, rest: Vec<Option<Control>>) -> (Vec<Control>, usize) {
    let mut all: Vec<Control> = first.into_iter().flatten().collect();
    let count = all.len();
    all.extend(rest.into_iter().flatten());
    (all, count)
}

fn prompt(maker: &Maker<'_>) -> (Vec<Control>, usize) {
    let shape = maker.config.prompt.shape();
    let filled = matches!(shape.fill, Fill::Soft | Fill::Solid);
    let two = shape.rows != Rows::One;
    let first = vec![
        maker.divider(filled),
        maker.field("joint", DIVIDERS),
        maker
            .direct("sign", SIGNS)
            .map(|c| c.named(["Símbolo", "Symbol"]).wide(56.0)),
        maker.field("sign", SIGNS),
        maker
            .one("fill", Look::Chips)
            .map(|c| c.named(["Relleno", "Fill"]).wide(110.0)),
        maker
            .one("mark", Look::Chips)
            .map(|c| c.named(["Logo", "Logo"]).wide(56.0)),
        maker
            .one("rows", Look::Chips)
            .map(|c| c.named(["Renglones", "Lines"]).wide(96.0)),
    ];
    let rest = vec![
        maker.direct("layout", STARTS).map(|c| Control {
            look: Look::Samples,
            ..c.named(["Empezar de", "Start from"])
        }),
        maker
            .one("icons", Look::Chips)
            .map(|c| c.named(["Íconos", "Icons"]).wide(172.0)),
        maker
            .one("words", Look::Chips)
            .map(|c| c.named(["Palabras", "Words"]).wide(172.0)),
        maker.frame(two),
        maker.hue("joint-color", ["Color del separador", "Divider color"]),
        maker.hue("sign-color", ["Color del símbolo", "Symbol color"]),
        Some(maker.root()),
        maker
            .one("charset", Look::Chips)
            .map(|c| c.named(["Letra", "Font"])),
        maker
            .one("ends", Look::Chips)
            .map(|c| c.named(["Orillas", "Edges"]).wide(110.0).unseen(!filled)),
        maker
            .one("gap", Look::Chips)
            .map(|c| c.named(["En medio", "In between"]).wide(132.0).unseen(!two)),
    ];
    all(first, rest)
}

fn colors(maker: &Maker<'_>) -> (Vec<Control>, usize) {
    // The two that follow something are not colors one can point at.
    let follows = |a: &Answer| matches!(a.value.as_deref(), Some("nosbar" | "wallpaper"));
    let accent = maker.one("accent", Look::Dots);
    let fixed = accent.clone().map(|c| only(c, |a| !follows(a)));
    let other = accent.map(|c| {
        let c = only(c, follows);
        let faces = c.faces.iter().zip(c.ask.answers()).map(|(face, answer)| {
            let name = match answer.value.as_deref() {
                Some("nosbar") => "nosbar",
                _ => in_ours(["Fondo de pantalla", "Wallpaper"]),
            };
            match face {
                Face::Hue(color, _) => Face::Named(*color, name.to_owned()),
                face => face.clone(),
            }
        });
        Control {
            faces: faces.collect(),
            look: Look::Chips,
            title: "",
            ..c.joined()
        }
    });
    all(
        vec![
            maker.one("palette", Look::Cards),
            fixed,
            other,
            maker.one("theme", Look::Chips),
        ],
        vec![
            maker
                .one("mine", Look::Dots)
                .map(|c| c.named(["Segundo color", "Second color"])),
            maker
                .one("error", Look::Dots)
                .map(|c| c.named(["Errores", "Errors"])),
            maker
                .one("colors", Look::Chips)
                .map(|c| c.named(["Cuántos colores", "How many colors"])),
        ],
    )
}

fn commands(maker: &Maker<'_>) -> (Vec<Control>, usize) {
    all(
        vec![
            maker.one("commands", Look::Lines),
            maker
                .one("past", Look::Chips)
                .map(|c| c.named(["Al dar Enter", "After Enter"]).wide(110.0)),
            maker.one("spacing", Look::Switch).map(|c| {
                c.named(["Espacio entre comandos", "Space between commands"])
                    .wide(72.0)
            }),
            maker
                .one("keep", Look::Samples)
                .map(|c| c.named(["Prompts pasados", "Past prompts"])),
        ],
        Vec::new(),
    )
}

/// The list of files.
fn list(maker: &Maker<'_>) -> (Vec<Control>, usize) {
    let mine = ["Con tus colores", "In your colors"];
    all(
        vec![
            maker.cell("lsd", in_ours(mine)),
            maker.alias("alias-ls", "ls → lsd"),
            maker.alias("alias-ll", "ll → lsd -l"),
            maker.alias("alias-la", "la → lsd -A"),
            maker.alias("alias-lt", "lt → lsd --tree"),
            maker.cell("list-header", in_ours(["Encabezado", "Header"])),
            maker.one("list-columns", Look::Chips),
            maker.one("list-icons", Look::Chips),
        ],
        vec![
            maker
                .one("list-colors", Look::Chips)
                .map(|c| c.named(["Colores", "Colors"])),
            maker.one("list-order", Look::Chips),
            maker.one("list-folders", Look::Chips),
            maker.one("list-date", Look::Chips),
            maker.one("list-size", Look::Chips),
            maker.cell(
                "ls-colors",
                in_ours(["También en tree, fd y zsh", "Also in tree, fd and zsh"]),
            ),
        ],
    )
}

/// The text of a file.
fn view(maker: &Maker<'_>) -> (Vec<Control>, usize) {
    all(
        vec![
            maker.cell("bat", in_ours(["Con tus colores", "In your colors"])),
            maker.alias("alias-cat", "cat → bat"),
            maker.cell("bat-numbers", in_ours(["Números", "Numbers"])),
            maker.cell("bat-grid", in_ours(["Cuadrícula", "Grid"])),
            maker.cell("bat-title", in_ours(["Nombre del archivo", "File name"])),
            maker.cell("bat-changes", in_ours(["Cambios de git", "Git changes"])),
            maker.cell("bat-wrap", in_ours(["Partir renglones", "Wrap lines"])),
        ],
        vec![maker.one("bat-paging", Look::Chips)],
    )
}

/// What one piece has, and how much of it is seen at once.
pub fn of_piece(maker: &Maker<'_>, piece: Piece) -> (Vec<Control>, usize) {
    let mut first = Vec::new();
    let mut rest = Vec::new();
    let main = MAIN.iter().find(|m| m.0 == piece).map(|m| m.1);
    let few = kind(piece).options.len() <= 2;
    for ask in menu::piece_asks(maker.config, piece) {
        let key = ask.key.rsplit('.').next().unwrap_or_default().to_owned();
        match key.as_str() {
            "color" => {
                let usual = maker.preview.own_color(piece);
                first.insert(0, maker.dots(ask, "", usual));
            }
            "show" if !COMES_AND_GOES.contains(&piece) => {}
            "show" | "with" => rest.push(maker.option(piece, ask)),
            "cut" => {
                let some = |a: &Answer| CUT.contains(&a.value.as_deref().unwrap_or("auto"));
                let whole = maker.option(piece, ask);
                first.push(only(whole.clone(), some));
                // These two only differ in a longer one.
                let mut other = only(whole, |a| !some(a)).named(["Otro recorte", "Other ways"]);
                let names = other.ask.answers().iter().map(|a| a.title.clone());
                other.faces = names.map(Face::Name).collect();
                rest.push(other);
            }
            key if main.map_or(few, |main| main.contains(&key)) => {
                first.push(maker.option(piece, ask));
            }
            _ => rest.push(maker.option(piece, ask)),
        }
    }
    let icon = maker.icon(piece);
    let at = 1.min(first.len());
    first.splice(at..at, icon);
    // One thing alone is not worth a step.
    let count = if rest.len() > 1 {
        first.len()
    } else {
        first.len() + rest.len()
    };
    first.extend(rest);
    (first, count)
}

/// With only some of its answers.
fn only(mut control: Control, stays: impl Fn(&Answer) -> bool) -> Control {
    let keep: Vec<bool> = control.ask.answers().iter().map(stays).collect();
    keep_some(&mut control, &keep);
    control
}

fn keep_some(control: &mut Control, keep: &[bool]) {
    if let What::Answers(all) = &mut control.ask.takes {
        let mut each = keep.iter();
        all.retain(|_| each.next().is_none_or(|k| *k));
    }
    let mut each = keep.iter();
    control.faces.retain(|_| each.next().is_none_or(|k| *k));
    let now = control.ask.now.filter(|now| keep[*now]);
    control.ask.now = now.map(|now| keep[..now].iter().filter(|k| **k).count());
}

/// Whether two colors are told apart in two small circles.
fn alike(one: Color, other: Color) -> bool {
    match (one, other) {
        (Color::Rgb(a), Color::Rgb(b)) => {
            let far = a.r.abs_diff(b.r) as u16 + a.g.abs_diff(b.g) as u16;
            far + (a.b.abs_diff(b.b) as u16) < 40
        }
        _ => one == other,
    }
}

/// The place where a setting is, for what goes back to be seen, and which of
/// the tools. The two of the terminal are beside what they change.
pub fn place_of(setting: &Setting) -> (Place, usize) {
    let bat = setting.key.starts_with("bat") || setting.key == "alias-cat";
    match setting.part {
        Part::Terminal if setting.key == "colors" => (Place::Colors, 0),
        Part::Shape | Part::Pieces | Part::Terminal => (Place::Prompt, 0),
        Part::Palette => (Place::Colors, 0),
        Part::Past | Part::Line => (Place::Commands, 0),
        Part::Tools => (Place::Tools, usize::from(bat)),
    }
}

/// Whether a choice needs two pieces together to be seen.
pub fn needs_two(key: &str) -> bool {
    matches!(key, "joint" | "joint-color")
}

impl Maker<'_> {
    fn ask(&self, key: &str) -> Option<Ask> {
        let setting = describe::settings().find(|s| s.key == key)?;
        let all = menu::asks(self.config, setting.part);
        all.into_iter().find(|a| a.key == key)
    }

    fn plain(&self, color: Color) -> Rgb {
        match color {
            Color::Rgb(rgb) => rgb,
            Color::Index(index) => indexed(index, &self.tones),
            Color::Default => self.tones.letter,
        }
    }

    /// A setting as it is offered here.
    fn one(&self, key: &str, look: Look) -> Option<Control> {
        Some(self.control(self.ask(key)?, look))
    }

    fn control(&self, ask: Ask, look: Look) -> Control {
        let faces = match look {
            Look::Switch | Look::Cell => Vec::new(),
            _ => (0..ask.answers().len())
                .map(|at| self.face(&ask, at))
                .collect(),
        };
        let title = match look {
            Look::Cards | Look::Lines => "",
            _ => ask.title,
        };
        Control {
            title,
            faces,
            ..Control::new(ask, look)
        }
    }

    /// A switch in a box with its name.
    fn cell(&self, key: &str, name: &str) -> Option<Control> {
        Some(Control {
            faces: vec![Face::Name(name.to_owned())],
            joined: true,
            ..Control::new(self.ask(key)?, Look::Cell)
        })
    }

    /// The same, with what one writes and what runs.
    fn alias(&self, key: &str, does: &str) -> Option<Control> {
        Some(Control {
            faces: vec![Face::Drawn(read(does))],
            ..self.cell(key, "")?
        })
    }

    fn direct(&self, key: &str, values: &[&str]) -> Option<Control> {
        let ask = menu::direct(self.config, key, values)?;
        Some(self.control(ask, Look::Chips))
    }

    fn field(&self, key: &str, values: &[&str]) -> Option<Control> {
        // Said by hand, in either of the two rows there can be.
        let ask = menu::written(self.config, key, values)?;
        Some(Control::new(ask, Look::Field).joined())
    }

    /// What goes between two pieces: signs, or with a background the ways one
    /// can end in the next. Always as many, for nothing to move.
    fn divider(&self, filled: bool) -> Option<Control> {
        let mut values = if filled { CUTS } else { DIVIDERS }.to_vec();
        let now = describe::get(self.config, "joint");
        let named = describe::settings().find(|s| s.key == "joint");
        let named = named.into_iter().flat_map(|s| s.choices).map(|c| c.value);
        // One that is of the other row is there all the same while it is on.
        let mut other = named.filter(|v| Some(*v) == now.as_deref() && !values.contains(v));
        if let (Some(other), Some(last)) = (other.next(), values.last_mut()) {
            *last = other;
        }
        let mut control = self.direct("joint", &values)?;
        if !filled {
            control
                .faces
                .iter_mut()
                .for_each(|face| self.stand_out(face));
        }
        Some(control.named(["Separador", "Divider"]).wide(96.0))
    }

    /// In a sample of two pieces, what is between them is what one looks at.
    fn stand_out(&self, face: &mut Face) {
        let Face::Drawn(cells) = face else { return };
        let quiet = Color::Rgb(self.tones.text2);
        let last = cells.len().saturating_sub(3);
        for (n, glyph) in cells.iter_mut().enumerate() {
            let piece = n == 0 || n >= last;
            glyph.fg = if piece { quiet } else { Color::Default };
        }
    }

    /// What holds the lines together; the last three are only for two.
    fn frame(&self, two: bool) -> Option<Control> {
        let values = ["none", "rail", "rule", "left", "right", "both"];
        let control = self.direct("frame", &values)?;
        let control = control.named(["Marco", "Frame"]).wide(76.0);
        let last = control.ask.now.is_some_and(|now| now > 2);
        Some(control.unseen(!two && last))
    }

    /// The sign for root.
    fn root(&self) -> Control {
        let title = ["Símbolo de root", "Symbol for root"];
        let ask = menu::free(self.config, "sign-root", title);
        Control::new(ask, Look::Field).named(title)
    }

    /// The color of the divider or of the sign.
    fn hue(&self, key: &str, title: [&'static str; 2]) -> Option<Control> {
        let ask = menu::color(self.config, key)?;
        let usual = if key == "joint-color" {
            Token::Frame
        } else {
            Token::Mine
        };
        Some(self.dots(ask, in_ours(title), self.preview.color(usual)))
    }

    /// Circles, one for each color there is: two names of the same one look
    /// like the same one twice, and only the first is there, or the one it has.
    fn dots(&self, ask: Ask, title: &'static str, usual: Color) -> Control {
        let own = |value: Option<&str>| matches!(value, None | Some("auto"));
        let color = |value: Option<&str>| match value {
            Some(value) if value != "auto" => self.preview.style_color(value),
            _ => usual,
        };
        let now = ask.now.map(|at| ask.answers()[at].value.clone());
        let mut seen: Vec<Color> = vec![usual];
        if let Some(Some(now)) = &now {
            seen.push(color(Some(now)));
        }
        let keep: Vec<bool> = ask
            .answers()
            .iter()
            .map(|answer| {
                let value = answer.value.as_deref();
                if own(value) || Some(&answer.value) == now.as_ref() {
                    return true;
                }
                let hue = color(value);
                let new = !seen.iter().any(|other| alike(*other, hue));
                seen.push(hue);
                new
            })
            .collect();
        let faces = ask.answers().iter().map(|answer| {
            let value = answer.value.as_deref();
            let follows = own(value).then_some(Icon::Reset);
            Face::Hue(self.plain(color(value)), follows)
        });
        let mut control = Control {
            faces: faces.collect(),
            title,
            ..Control::new(ask, Look::Dots)
        };
        keep_some(&mut control, &keep);
        control
    }

    /// The drawing of a piece, none, or any other.
    fn icon(&self, piece: Piece) -> Vec<Control> {
        let english = self.preview.canvas.english;
        let sign = kind(piece).icon.of(self.config.prompt.charset, english);
        if sign.is_empty() {
            return Vec::new();
        }
        let [ready, own] = menu::icon(self.config, piece, self.preview.has_icon(piece));
        let drawn = self.preview.ink(sign, Token::Text, false);
        let faces = vec![Face::Drawn(read(&drawn)), Face::Icon(Icon::Nothing)];
        vec![
            Control {
                faces,
                title: ready.title,
                ..Control::new(ready, Look::Chips).wide(56.0)
            },
            Control::new(own, Look::Field).joined(),
        ]
    }

    /// An option of a piece: its values as they are drawn, if that tells one
    /// from another.
    fn option(&self, piece: Piece, mut ask: Ask) -> Control {
        let (title, look) = match &ask.takes {
            What::Number(..) => (ask.title, Look::Number),
            What::Text(_) => (ask.title, Look::Field),
            What::Answers(_) if ask.is_switch() => (ask.title, Look::Wide),
            What::Answers(all) if ask.key.ends_with(".show") => {
                // Yes, always; no, when it has something to say.
                let mut all = all.clone();
                all.reverse();
                ask.now = ask.now.map(|now| all.len() - 1 - now);
                ask.takes = What::Answers(all);
                (in_ours(["Siempre visible", "Always there"]), Look::Wide)
            }
            What::Answers(_) if ask.key.ends_with(".with") => {
                (in_ours(["Sale con", "Shown with"]), Look::Chips)
            }
            What::Answers(_) => (ask.title, Look::Chips),
        };
        let mut faces: Vec<Face> = ask
            .answers()
            .iter()
            .map(|a| Face::Name(a.title.clone()))
            .collect();
        // Whether it is drawn is of the option, and not of what the others are
        // now: a button does not become another one.
        let name = ask.key.rsplit('.').next().unwrap_or_default();
        let options = kind(piece).options;
        let names = options.iter().any(|o| {
            let few = matches!(o.takes, Takes::Names(_));
            o.name == name && few && !matches!(name, "links" | "start")
        });
        if look == Look::Chips && names {
            let each = (0..ask.answers().len())
                .map(|at| (self.with)(&ask.answer(self.config, at)).option(piece));
            faces = each.map(|text| Face::Drawn(read(&text))).collect();
        }
        Control {
            title,
            faces,
            ..Control::new(ask, look)
        }
    }

    /// Text over the quiet background of a line of its own.
    fn band(&self) -> Vec<Glyph> {
        let mut plain = self.config.clone();
        plain.prompt.reshape.fill = Some(Fill::None);
        let pair = read(&(self.with)(&plain).pair(Pair::Plain));
        let bg = self.preview.color(Token::Box);
        let blank = std::iter::repeat_n(BLANK, 2);
        let all = blank.clone().chain(pair).chain(blank);
        all.map(|glyph| Glyph { bg, ..glyph }).collect()
    }

    /// Three commands that ran, with the prompts that stay whole.
    fn past(&self, value: &str) -> Vec<Vec<Glyph>> {
        let folder = |name| self.preview.ink(name, Token::Mine, false);
        let sign = self.preview.ink("❯", Token::Mine, false);
        let whole = match value {
            "none" => [false; 3],
            "moved" => [false, true, false],
            _ => [true; 3],
        };
        let ran = [("~", "id"), ("~/htb", "ls"), ("~/htb", "whoami")];
        let rows = ran.iter().zip(whole).map(|((name, command), whole)| {
            let before = if whole {
                format!("{} ", folder(name))
            } else {
                String::new()
            };
            read(&format!("{before}{sign} {}", self.preview.line(command)))
        });
        rows.collect()
    }

    /// How an answer is seen.
    fn face(&self, ask: &Ask, at: usize) -> Face {
        let answer = &ask.answers()[at];
        let value = answer.value.as_deref().unwrap_or_default();
        let new = || (self.with)(&ask.answer(self.config, at));
        let drawn = |text: &str| Face::Drawn(read(text));
        let name = || Face::Name(answer.title.clone());
        match (ask.key.as_str(), value) {
            ("sign" | "mark", "none") => Face::Icon(Icon::Nothing),
            ("sign", value) => drawn(&self.preview.ink(value, Token::Mine, false)),
            ("mark", _) => drawn(&new().start()),
            ("fill", "band") => Face::Drawn(self.band()),
            ("ends", _) => {
                // The background it brings, if there is none to end.
                let mut config = ask.answer(self.config, at);
                if !matches!(config.prompt.shape().fill, Fill::Soft | Fill::Solid) {
                    config.prompt.reshape.fill = Some(Fill::Solid);
                }
                drawn(&(self.with)(&config).pair(Pair::Plain))
            }
            ("joint" | "fill", _) => drawn(&new().pair(Pair::Plain)),
            ("icons", _) => drawn(&new().pair(Pair::Icons)),
            ("words", _) => drawn(&new().pair(Pair::Words)),
            ("rows", "one") => Face::Sketch(Sketch::One),
            ("rows", "above") => Face::Sketch(Sketch::Above),
            ("rows", "below") => Face::Sketch(Sketch::Below),
            ("frame", value) => Face::Sketch(match value {
                "left" => Sketch::Left,
                "right" => Sketch::Right,
                "both" => Sketch::Both,
                "rail" => Sketch::Rail,
                "rule" => Sketch::Rule,
                _ => Sketch::Loose,
            }),
            ("gap", value) => {
                let between = match value {
                    "dots" => " · · · ",
                    "line" => " ───── ",
                    _ => "       ",
                };
                let mut face = drawn(&format!("~{between}git"));
                self.stand_out(&mut face);
                face
            }
            ("layout", _) => {
                let rows = new().look(26);
                Face::Stack(rows.iter().map(|row| read(row)).collect())
            }
            ("keep", value) => Face::Stack(self.past(value)),
            ("past", _) => drawn(&new().past("ls", "14:32")),
            ("commands", _) => drawn(&new().line("nxc smb 10.10.11.42 -u svc_web -p $PASS")),
            ("palette", _) => {
                let new = new();
                let tones = Tones::new(&new.theme.palette, self.system);
                let own = |color| match color {
                    Color::Rgb(rgb) => rgb,
                    Color::Index(index) => indexed(index, &tones),
                    Color::Default => tones.letter,
                };
                Face::Palette {
                    name: answer.title.clone(),
                    ground: tones.terminal,
                    letter: tones.letter,
                    colors: new.colors().into_iter().map(own).collect(),
                }
            }
            (_, value) => match ask.shown {
                Shown::Hue(token) => {
                    let color = self.plain(new().palette().color(token));
                    Face::Hue(color, (value == "auto").then_some(Icon::Reset))
                }
                _ => name(),
            },
        }
    }
}
