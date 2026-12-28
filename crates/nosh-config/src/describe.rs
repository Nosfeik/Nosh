//! What there is to choose, said once: the window and the wizard offer what is
//! in this list, by the names it has.
//!
//! Each [`Setting`] has its key in the file, the part of the menu it is found
//! in, its name, its choices with theirs, and what is drawn so that each
//! choice is seen instead of explained. [`now`] and [`choose`] read and change
//! any of them; [`get`] and [`set`] do it with every key of the file. The
//! pieces are in `nosh_prompt::piece`, each with the same: group, name,
//! options and a sample.

use crate::section::piece::Side;
use crate::section::shape::{self, Icons, Reshape, Sign};
use crate::section::{Config, Layout, Mark, Piece, Typed};
use crate::{Problem, Token, scheme};
use std::collections::BTreeMap;
use toml_edit::{Item, Table};

/// The parts of the menu, in the order they are gone through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Part {
    /// How the prompt is drawn.
    Shape,
    /// What it says, and where.
    Pieces,
    /// The colors of everything.
    Palette,
    /// What is left of a prompt after Enter.
    Past,
    /// The command line.
    Line,
    /// The programs that wear the palette.
    Tools,
    /// What the terminal can do, for when it is not guessed right.
    Terminal,
}

pub const PARTS: &[(Part, [&str; 2])] = &[
    (Part::Shape, ["Forma", "Shape"]),
    (Part::Pieces, ["Piezas", "Pieces"]),
    (Part::Palette, ["Colores", "Colors"]),
    (Part::Past, ["Al dar Enter", "After Enter"]),
    (Part::Line, ["Línea", "Line"]),
    (Part::Tools, ["Herramientas", "Tools"]),
    (Part::Terminal, ["Terminal", "Terminal"]),
];

/// The order to go through them one by one: first what the terminal can draw,
/// because every other choice is drawn with it.
pub const ASKED: &[Part] = &[
    Part::Terminal,
    Part::Shape,
    Part::Pieces,
    Part::Palette,
    Part::Line,
    Part::Past,
    Part::Tools,
];

/// What is drawn beside a choice, with the settings as they would be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// A whole look: a prompt with room for both of its sides.
    Look,
    /// A prompt with something to say.
    Prompt,
    /// The same with all the drawings there are, to see if the font has them.
    Font,
    /// The prompt again, in little room: it only changes one of its signs.
    Sign,
    /// A command that already ran, and its output.
    Past,
    /// A command line.
    Line,
    /// All of its colors.
    Swatch,
    /// The one color it decides.
    Hue(Token),
    /// What a tool writes: a list of files, the text of one.
    Tool,
    /// The piece it is about, alone.
    Piece,
    /// Nothing: its name says it all.
    Name,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Choice {
    /// As it is written in the file.
    pub value: &'static str,
    /// In Spanish and in English, as every title here.
    pub title: [&'static str; 2],
}

impl Choice {
    pub const fn new(value: &'static str, title: [&'static str; 2]) -> Self {
        Self { value, title }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Setting {
    pub key: &'static str,
    pub part: Part,
    pub title: [&'static str; 2],
    pub choices: &'static [Choice],
    pub shown: Shown,
    /// It is seen when its part is opened; the others, when one asks for the
    /// detail.
    pub first: bool,
}

/// The settings of the tools, which are described beside what they mean.
const TOOLS: &[Setting] = crate::section::tools::SETTINGS;

/// Every setting there is to choose, with those of the tools.
pub fn settings() -> impl Iterator<Item = &'static Setting> {
    SETTINGS.iter().chain(TOOLS)
}

/// The settings that put another program behind a command of yours. The wizard
/// turns all of them on together, and none is on by itself.
pub fn aliases() -> impl Iterator<Item = &'static Setting> {
    settings().filter(|s| s.key.starts_with("alias-"))
}

/// What there is to choose of any piece, with its key after `piece.NAME.`; the
/// options only one has are in its own description.
pub const OWN: &[Setting] = &[
    Setting {
        key: "show",
        part: Part::Pieces,
        title: ["Sale", "Shown"],
        choices: &[
            Choice::new("useful", ["Cuando importa", "When it matters"]),
            Choice::new("always", ["Siempre", "Always"]),
        ],
        shown: Shown::Name,
        first: true,
    },
    Setting {
        key: "color",
        part: Part::Pieces,
        title: ["Color", "Color"],
        choices: &[
            Choice::new("accent", ["Acento", "Accent"]),
            Choice::new("mine", ["Mío", "Mine"]),
            Choice::new("command", ["Orden", "Command"]),
            Choice::new("option", ["Opción", "Option"]),
            Choice::new("string", ["Texto", "Text"]),
            Choice::new("path", ["Ruta", "Path"]),
            Choice::new("change", ["Cambio", "Change"]),
            Choice::new("error", ["Error", "Error"]),
            Choice::new("text", ["Letra", "Letter"]),
            Choice::new("dim", ["Tenue", "Dim"]),
        ],
        shown: Shown::Piece,
        first: true,
    },
];

/// What the wizard asks instead of the title, where it is not a matter of taste.
pub const QUESTIONS: &[(&str, [&str; 2])] =
    &[("charset", ["¿Cuál se ve bien?", "Which one looks right?"])];

/// The sides of a prompt, as the configurators call them. The last two are the
/// line of the command, for the looks where the rest has one of its own.
pub const SIDES: &[(Side, [&str; 2])] = &[
    (Side::Left, ["Izquierda", "Left"]),
    (Side::Right, ["Derecha", "Right"]),
    (Side::Before, ["Antes de la orden", "Before the command"]),
    (Side::Beside, ["Junto a la orden", "Beside the command"]),
];

/// Where everything goes, ready to be taken: what each side has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arrangement {
    pub title: [&'static str; 2],
    /// `None`: as the look has it.
    pub sides: Option<[&'static [Piece]; 2]>,
}

pub const ARRANGEMENTS: &[Arrangement] = &[
    Arrangement {
        title: ["Lo de siempre", "The usual"],
        sides: None,
    },
    Arrangement {
        title: ["VPN a la izquierda", "VPN at the left"],
        sides: Some([
            &[Piece::Machine, Piece::Dir, Piece::Vpn, Piece::Git],
            &[Piece::Result, Piece::Target],
        ]),
    },
    Arrangement {
        title: ["Con la hora", "With the time"],
        sides: Some([
            &[Piece::Machine, Piece::Dir, Piece::Git],
            &[Piece::Result, Piece::Vpn, Piece::Target, Piece::Time],
        ]),
    },
    Arrangement {
        title: ["Lo mínimo", "The least"],
        sides: Some([&[Piece::Dir], &[Piece::Target]]),
    },
];

impl Arrangement {
    /// Puts it in the settings.
    pub fn take(&self, config: &mut Config) {
        let sides = self.sides.map(|sides| {
            let own = |all: &[Piece]| all.to_vec();
            [own(sides[0]), own(sides[1]), Vec::new(), Vec::new()]
        });
        place(config, sides);
    }

    pub fn is(&self, config: &Config) -> bool {
        let mut taken = config.clone();
        self.take(&mut taken);
        (&taken.prompt.lists, &taken.prompt.pieces) == (&config.prompt.lists, &config.prompt.pieces)
    }
}

/// Says which pieces go in each side, in the order of [`SIDES`], and that
/// there are no others. `None`: the usual ones, where the look has them.
pub fn place(config: &mut Config, sides: Option<[Vec<Piece>; 4]>) {
    let prompt = &mut config.prompt;
    prompt.lists = Default::default();
    prompt.pieces = Piece::USUAL.to_vec();
    let Some(sides) = sides else { return };
    // One of the usual ones that is in no list would go where the look says.
    prompt
        .pieces
        .retain(|p| sides.iter().any(|s| s.contains(p)));
    for ((side, _), pieces) in SIDES.iter().zip(sides) {
        let main = matches!(side, Side::Left | Side::Right);
        prompt
            .lists
            .set(*side, (main || !pieces.is_empty()).then_some(pieces));
    }
}

/// The settings that besides their names take any text of up to
/// [`Typed::CELLS`](crate::section::Typed::CELLS) cells, and some worth
/// offering.
pub const TYPED: &[(&str, &[&str])] = &[
    ("joint", &["❯", ">", "|", "/", "·", "•", "~", "::"]),
    ("sign", &["❯", ">", "$", "#", "λ", "→", "»"]),
];

/// The least a prompt says: the folder and the sign, in a line and without
/// anything behind. It is where who has no settings starts from; the ones of
/// [`Config::default`] are for the files that say nothing.
pub fn minimal(config: &mut Config) {
    let prompt = &mut config.prompt;
    prompt.take(Layout::Classic);
    prompt.reshape = Reshape {
        // Said as anybody would write it, and with the color of an error
        // after one: there is no mark to have it.
        sign: Typed::new("❯").ok().map(Sign::Typed),
        // Nobody knows yet what the font has.
        icons: Some(Icons::None),
        ..Reshape::default()
    };
    prompt.mark = Mark::None;
    prompt.own.clear();
    place(
        config,
        Some([vec![Piece::Dir], Vec::new(), Vec::new(), Vec::new()]),
    );
}

/// The keys that are a list or a free value, and the tables. A name that ends
/// in a dot is the start of many.
const FREE: &[&str] = &[
    "pieces",
    "left",
    "right",
    "before",
    "beside",
    "slow",
    "joint-color",
    "sign-color",
    "sign-root",
    "secrets",
    "hashes",
    "engagements",
    "nosbar",
    "fzf-keys",
    "keys.",
    "list.icons.",
    "piece.",
    "palettes.",
    "styles.",
    "styles-dark.",
    "styles-light.",
];

/// The choices of a setting, here or, in parentheses, beside what they are.
macro_rules! choices {
    ({ $($value:literal $name:tt)* }) => {
        &[$(Choice { value: $value, title: $name },)*]
    };
    (($place:path)) => {
        $place
    };
}

macro_rules! settings {
    ($($part:ident $key:literal $title:tt ($($shown:tt)*) $first:literal
        $choices:tt)*) => {
        /// Every setting with a few values, in the order they are offered.
        pub const SETTINGS: &[Setting] = &[$(Setting {
            key: $key,
            part: Part::$part,
            title: $title,
            choices: choices!($choices),
            shown: Shown::$($shown)*,
            first: $first,
        },)*];
    };
}

settings! {
    Palette "palette" ["Paleta", "Palette"] (Swatch) true (scheme::CHOICES)
    Palette "theme" ["Tema", "Theme"] (Swatch) true {
        "system" ["Sistema", "System"]
        "dark" ["Oscuro", "Dark"]
        "light" ["Claro", "Light"]
        "ansi" ["Terminal", "Terminal"]
    }
    Palette "accent" ["Acento", "Accent"] (Hue(Token::Accent)) true {
        "nosbar" ["nosbar", "nosbar"]
        "wallpaper" ["Fondo", "Wallpaper"]
        "mono" ["Mono", "Mono"]
        "blue" ["Azul", "Blue"]
        "teal" ["Turquesa", "Teal"]
        "green" ["Verde", "Green"]
        "yellow" ["Amarillo", "Yellow"]
        "orange" ["Naranja", "Orange"]
        "red" ["Rojo", "Red"]
        "pink" ["Rosa", "Pink"]
        "purple" ["Morado", "Purple"]
        "slate" ["Pizarra", "Slate"]
    }
    Palette "mine" ["Mío", "Mine"] (Hue(Token::Mine)) false {
        "auto" ["Azul", "Blue"]
        "sky" ["Cielo", "Sky"]
        "teal" ["Turquesa", "Teal"]
        "amber" ["Ámbar", "Amber"]
        "purple" ["Morado", "Purple"]
    }
    Palette "error" ["Error", "Error"] (Hue(Token::Error)) false {
        "auto" ["Automático", "Automatic"]
        "amber" ["Ámbar", "Amber"]
        "red" ["Rojo", "Red"]
        "magenta" ["Magenta", "Magenta"]
    }
    Shape "layout" ["Forma", "Shape"] (Look) true (shape::LAYOUTS)
    Shape "mark" ["Marca", "Mark"] (Sign) true {
        "ghost" ["Fantasma", "Ghost"]
        "logo" ["Logo", "Logo"]
        "none" ["Nada", "None"]
    }
    Shape "icons" ["Íconos", "Icons"] (Prompt) true {
        "none" ["Ninguno", "None"]
        "few" ["Pocos", "Few"]
        "many" ["Muchos", "Many"]
    }
    Shape "words" ["Palabras", "Words"] (Prompt) true {
        "few" ["Pocas", "Few"]
        "many" ["Muchas", "Many"]
    }
    Shape "rows" ["Renglones", "Rows"] (Prompt) false {
        "one" ["Uno", "One"]
        "above" ["Arriba", "Above"]
        "below" ["Abajo", "Below"]
    }
    Shape "sides" ["Lados", "Sides"] (Prompt) false {
        "split" ["Los dos", "Both"]
        "left" ["Izquierda", "Left"]
        "right" ["Derecha", "Right"]
    }
    Shape "fill" ["Relleno", "Fill"] (Prompt) false {
        "none" ["Nada", "None"]
        "band" ["Banda", "Band"]
        "soft" ["Suave", "Soft"]
        "solid" ["Lleno", "Solid"]
    }
    Shape "joint" ["Unión", "Joint"] (Prompt) false {
        "space" ["Aire", "Space"]
        "dot" ["Punto", "Dot"]
        "bar" ["Barra", "Bar"]
        "slash" ["Diagonal", "Slash"]
        "flat" ["Recta", "Flat"]
        "point" ["Punta", "Point"]
        "round" ["Redonda", "Round"]
        "slant" ["Inclinada", "Slant"]
    }
    Shape "ends" ["Puntas", "Ends"] (Prompt) false {
        "flat" ["Rectas", "Flat"]
        "point" ["Punta", "Point"]
        "round" ["Redondas", "Round"]
        "slant" ["Inclinadas", "Slant"]
        "fade" ["Difusas", "Fade"]
    }
    Shape "frame" ["Marco", "Frame"] (Prompt) false {
        "none" ["Nada", "None"]
        "left" ["Izquierda", "Left"]
        "right" ["Derecha", "Right"]
        "both" ["Los dos", "Both"]
        "rail" ["Riel", "Rail"]
        "rule" ["Regla", "Rule"]
    }
    Shape "gap" ["Hueco", "Gap"] (Prompt) false {
        "blank" ["Vacío", "Blank"]
        "dots" ["Puntos", "Dots"]
        "line" ["Línea", "Line"]
    }
    Shape "sign" ["Signo", "Sign"] (Sign) false {
        "none" ["Nada", "None"]
        "arrow" ["Flecha", "Arrow"]
    }
    Past "past" ["Pasado", "Past"] (Past) true {
        "arrow" ["Flecha", "Arrow"]
        "dot" ["Punto", "Dot"]
        "time" ["Hora", "Time"]
        "none" ["Nada", "None"]
    }
    Past "keep" ["Completos", "Whole"] (Past) true {
        "none" ["Ninguno", "None"]
        "moved" ["Carpeta nueva", "New folder"]
        "all" ["Todos", "All"]
    }
    Past "spacing" ["Aire", "Spacing"] (Past) true {
        "true" ["Sí", "Yes"]
        "false" ["No", "No"]
    }
    Line "commands" ["Resaltado", "Highlighting"] (Line) true {
        "vivid" ["Vivo", "Vivid"]
        "soft" ["Suave", "Soft"]
        "marked" ["Marcado", "Marked"]
        "off" ["Apagado", "Off"]
    }
    Terminal "charset" ["Letra", "Font"] (Font) true {
        "auto" ["Automática", "Automatic"]
        "nerd" ["Nerd Font", "Nerd Font"]
        "nerd2" ["Nerd Font 2", "Nerd Font 2"]
        "unicode" ["Unicode", "Unicode"]
        "ascii" ["ASCII", "ASCII"]
    }
    Terminal "colors" ["Colores", "Colors"] (Swatch) false {
        "auto" ["Automáticos", "Automatic"]
        "24" ["Millones", "Millions"]
        "256" ["256", "256"]
        "16" ["16", "16"]
        "8" ["8", "8"]
        "0" ["Ninguno", "None"]
    }
}

fn one(key: &str, value: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(key.to_owned(), value.to_owned())])
}

/// The settings with another value of a key, as if it was in the file, or why
/// it cannot be.
pub fn set(config: &Config, key: &str, value: &str) -> Result<Config, Problem> {
    let known = settings().any(|s| s.key == key)
        || FREE.iter().any(|name| match name.ends_with('.') {
            true => key.len() > name.len() && key.starts_with(name),
            false => key == *name,
        });
    if !known {
        return Err(Problem::new(key, "no hay un ajuste así", None));
    }
    let mut problems = Vec::new();
    let mut new = config.with_problems(&one(key, value), &mut problems);
    if let Some(problem) = problems.into_iter().next() {
        return Err(problem);
    }
    // A layout comes as it is, without what was changed of the one before.
    if new.prompt.layout != config.prompt.layout {
        new.prompt.reshape = Reshape::default();
    }
    // What the layout already has is not said again.
    if Reshape::KEYS.contains(&key) {
        let own = config.with(&one(key, "auto"));
        if own.prompt.shape() == new.prompt.shape() {
            new = own;
        }
    }
    Ok(new)
}

/// [`set`] for a choice of the list, which always can be.
pub fn choose(config: &Config, setting: &Setting, choice: &Choice) -> Config {
    set(config, setting.key, choice.value).unwrap_or_else(|_| config.clone())
}

/// A key as if nobody had said it. Only for the ones of a piece: the others go
/// back by choosing the value they had.
pub fn unset(config: &Config, key: &str) -> Config {
    let mut new = config.clone();
    let name = key.strip_prefix("piece.").and_then(|k| k.split_once('.'));
    if let Some((piece, key)) = name
        && let Some(piece) = Piece::named(piece)
        && let Some(own) = new.prompt.own.get_mut(&piece)
    {
        own.set(key, None);
        if own.is_empty() {
            new.prompt.own.remove(&piece);
        }
    }
    new
}

/// Which of its choices a setting has now; none, when it has a value of its
/// own (an accent written by hand).
pub fn now(config: &Config, setting: &Setting) -> Option<usize> {
    let mine = settled(config.clone());
    let same = |choice: &Choice| settled(config.with(&one(setting.key, choice.value))) == mine;
    setting.choices.iter().position(same)
}

/// The value of a key, as it would be written; `None` when nobody has said it
/// and it has no value of its own.
pub fn get(config: &Config, key: &str) -> Option<String> {
    if let Some(setting) = settings().find(|s| s.key == key)
        && let Some(at) = now(config, setting)
    {
        return Some(setting.choices[at].value.to_owned());
    }
    if key == "pieces" {
        let names: Vec<&str> = config.prompt.pieces.iter().map(|p| p.name()).collect();
        return Some(names.join(","));
    }
    let mut root = Table::new();
    config.write(&Config::default(), &mut root);
    let item = find(&root, key)?;
    let text = match item.as_array() {
        Some(all) => {
            let words: Vec<&str> = all.iter().filter_map(|v| v.as_str()).collect();
            words.join(",")
        }
        None => match item.as_str() {
            Some(text) => text.to_owned(),
            None => item.as_value()?.to_string().trim().to_owned(),
        },
    };
    Some(text)
}

/// A key by its whole name: any part of it can have dots.
fn find<'a>(table: &'a dyn toml_edit::TableLike, key: &str) -> Option<&'a Item> {
    table.get(key).or_else(|| {
        key.match_indices('.').find_map(|(at, _)| {
            let inner = table.get(&key[..at])?.as_table_like()?;
            find(inner, &key[at + 1..])
        })
    })
}

/// With everything of its shape said, so that two that draw the same are the
/// same.
fn settled(mut config: Config) -> Config {
    config.prompt.reshape = Reshape::whole(config.prompt.shape());
    config
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Accent;
    use crate::File;
    use crate::section::shape::{Fill, Joint, LAYOUT};
    use std::path::Path;

    fn setting(key: &str) -> &'static Setting {
        SETTINGS.iter().find(|s| s.key == key).unwrap()
    }

    #[test]
    fn every_choice_is_a_value_of_the_file() {
        let config = Config::default();
        for setting in SETTINGS {
            for (at, choice) in setting.choices.iter().enumerate() {
                let new = set(&config, setting.key, choice.value).unwrap();
                let what = format!("{} = {}", setting.key, choice.value);
                assert_eq!(now(&new, setting), Some(at), "{what}");
                assert_eq!(
                    get(&new, setting.key).as_deref(),
                    Some(choice.value),
                    "{what}"
                );
                assert!(choice.title.iter().all(|t| !t.is_empty()), "{what}");
            }
        }
    }

    #[test]
    fn nothing_is_left_out() {
        for key in Reshape::KEYS {
            assert_eq!(setting(key).part, Part::Shape);
        }
        let values = |key: &str| setting(key).choices.iter().map(|c| c.value);
        assert!(values("layout").eq(LAYOUT.iter().map(|l| l.0)));
        assert!(values("palette").eq(scheme::names()));
        for (part, _) in PARTS {
            // The pieces and the tools describe themselves.
            let own = matches!(part, Part::Pieces | Part::Tools);
            let first = SETTINGS.iter().any(|s| s.part == *part && s.first);
            assert!(own || first, "{part:?}");
        }
    }

    #[test]
    fn every_part_is_gone_through() {
        for (part, _) in PARTS {
            assert!(ASKED.contains(part), "{part:?}");
        }
        assert_eq!(ASKED.len(), PARTS.len());
        for setting in OWN {
            for choice in setting.choices {
                let key = format!("piece.vpn.{}", setting.key);
                let new = set(&Config::default(), &key, choice.value).unwrap();
                assert_eq!(get(&new, &key).as_deref(), Some(choice.value), "{key}");
                assert_eq!(unset(&new, &key), Config::default());
            }
        }
    }

    #[test]
    fn an_arrangement_is_taken_and_told() {
        for one in ARRANGEMENTS {
            let mut config = Config::default();
            config
                .prompt
                .lists
                .set(Side::Before, Some(vec![Piece::Git]));
            assert!(!one.is(&config), "{:?}", one.title);
            one.take(&mut config);
            let is: Vec<bool> = ARRANGEMENTS.iter().map(|a| a.is(&config)).collect();
            assert_eq!(is.iter().filter(|i| **i).count(), 1, "{:?}", one.title);
            assert!(one.is(&config));
            let Some(sides) = one.sides else { continue };
            // Nothing is there that nobody asked for.
            assert_eq!(config.prompt.wanted(), sides.concat());
        }
    }

    #[test]
    fn what_a_layout_says_is_what_there_is_now() {
        let mut config = Config::default();
        config.prompt.layout = Layout::Islands;
        assert_eq!(get(&config, "fill").as_deref(), Some("soft"));
        let solid = set(&config, "fill", "solid").unwrap();
        assert_eq!(solid.prompt.shape().fill, Fill::Solid);
        // Another layout takes it away.
        let side = set(&solid, "layout", "side").unwrap();
        assert_eq!(side.prompt.shape(), Layout::Side.shape());
        config.look.accent = Accent::parse("#ff8800").unwrap();
        assert_eq!(now(&config, setting("accent")), None);
        assert_eq!(get(&config, "accent").as_deref(), Some("#ff8800"));
    }

    #[test]
    fn any_key_by_its_name() {
        let mut config = Config::default();
        for (key, value) in [
            ("piece.vpn.side", "left"),
            ("piece.target.like.*.42", "error bold"),
            ("left", "dir,vpn,git"),
            ("pieces", "dir,git"),
            ("slow", "3"),
            ("styles.ip", "accent"),
            ("palettes.noche.dark.accent", "#ff8800"),
            ("palette", "noche"),
            ("joint", ">"),
            ("joint-color", "#ff8800"),
            ("sign", "λ"),
            ("sign-color", "accent bold"),
            ("sign-root", "!!"),
            ("piece.dir.color", "#ff8800"),
            ("list.icons.Finanzas", "loot"),
            ("list.icons.*.nessus", "λ"),
        ] {
            config = set(&config, key, value).unwrap();
            assert_eq!(get(&config, key).as_deref(), Some(value), "{key}");
        }
        assert_eq!(get(&config, "right"), None);
        for (key, value) in [
            ("plaid", "1"),
            ("piece.", "1"),
            ("piece.clock.side", "left"),
            ("piece.vpn.side", "up"),
            ("left", "dir,clock"),
            ("fill", "plaid"),
            ("joint", "<<<<"),
            ("joint", ""),
            ("sign", "漢字"),
            ("sign-root", "root"),
            ("sign-color", "plaid"),
            ("piece.dir.color", "ff8800"),
            ("list.icons.", "loot"),
            ("list.icons.Finanzas", "plaid"),
            ("list.icons.*.tar.gz", "loot"),
        ] {
            assert!(set(&config, key, value).is_err(), "{key} = {value}");
        }
    }

    #[test]
    fn any_short_text_goes_between_two_pieces_and_before_the_command() {
        for (key, offered) in TYPED {
            let ask = setting(key);
            for text in *offered {
                let new = set(&Config::default(), key, text).unwrap();
                assert_eq!(get(&new, key).as_deref(), Some(*text), "{key}");
                assert_eq!(now(&new, ask), None, "it is none of its names");
                assert_eq!(set(&new, key, "auto"), Ok(Config::default()));
            }
        }
        // A name goes before a text that is the same.
        let bar = set(&Config::default(), "joint", "bar").unwrap();
        assert_eq!(bar.prompt.shape().joint, Joint::Bar);
        let told = set(&bar, "joint", "=====").unwrap_err().to_string();
        assert_eq!(
            told,
            "joint: no es un nombre, y como texto pasa de tres celdas"
        );
        let mut file = File::of(Path::new("/nowhere"), "joint = \"|\" # mine\n").unwrap();
        assert_eq!(file.problems(), []);
        file.choose(|c| *c = set(c, "joint", "slash").unwrap());
        assert_eq!(file.text(), "joint = \"slash\" # mine\n");
        file.choose(|c| *c = set(c, "joint", "::").unwrap());
        assert_eq!(file.text(), "joint = \"::\" # mine\n");
    }

    #[test]
    fn the_least_is_a_folder_and_a_sign() {
        let mut file = File::of(Path::new("/nowhere"), "").unwrap();
        file.choose(minimal);
        let want = "\
sign = \"❯\"
icons = \"none\"
pieces = [\"dir\"]
left = [\"dir\"]
right = []
mark = \"none\"
";
        assert_eq!(file.text(), want);
        let prompt = &file.config().prompt;
        assert_eq!(prompt.wanted(), [Piece::Dir]);
        // What is turned on after it goes with it, and nothing else does.
        file.choose(|c| {
            let sides = [
                vec![Piece::Dir, Piece::Vpn],
                Vec::new(),
                Vec::new(),
                Vec::new(),
            ];
            place(c, Some(sides));
        });
        assert_eq!(file.config().prompt.wanted(), [Piece::Dir, Piece::Vpn]);
        // Of whoever has settings, the rest is left as it was.
        let mut other = Config::default();
        other.look.accent = Accent::parse("blue").unwrap();
        minimal(&mut other);
        assert_eq!(get(&other, "accent").as_deref(), Some("blue"));
    }
}
