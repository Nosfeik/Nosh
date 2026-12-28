//! What there is to choose, as both configurators offer it: made from
//! `nosh_config::describe` and from what each piece says of itself.

use nosh_config::describe::{self, ASKED, PARTS, Part, SIDES, Setting, Shown, settings};
use nosh_config::section::piece::{PIECES, Side};
use nosh_config::section::shape::{Rows, Sides};
use nosh_config::section::{Config, Piece};
use nosh_prompt::piece::{self, Group, Takes, kind};
use nosh_spec::Lang;

/// Something to choose.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ask {
    /// As it is written in the file.
    pub key: String,
    pub title: &'static str,
    pub takes: What,
    pub shown: Shown,
    /// It is seen without asking for the detail.
    pub first: bool,
    /// Which of its answers it has now; none, when it is written by hand.
    pub now: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    Answers(Vec<Answer>),
    /// A number, up to the second one.
    Number(u32, u32),
    /// Whatever one writes.
    Text(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// `None`: as if nobody had said it.
    pub value: Option<String>,
    pub title: String,
}

impl Ask {
    fn of(setting: &Setting, config: &Config) -> Self {
        let answers = setting.choices.iter().map(|choice| Answer {
            value: Some(choice.value.to_owned()),
            title: in_ours(choice.title).to_owned(),
        });
        Self {
            key: setting.key.to_owned(),
            title: in_ours(setting.title),
            takes: What::Answers(answers.collect()),
            // Each tool has its own drawing for each of its settings.
            shown: match setting.part {
                Part::Tools => Shown::Tool,
                _ => setting.shown,
            },
            first: setting.first,
            now: describe::now(config, setting),
        }
    }

    pub fn answers(&self) -> &[Answer] {
        match &self.takes {
            What::Answers(all) => all,
            _ => &[],
        }
    }

    /// The settings with one of its answers.
    pub fn answer(&self, config: &Config, at: usize) -> Config {
        match self.answers().get(at).map(|a| a.value.as_deref()) {
            Some(Some(value)) => self.write(config, value),
            Some(None) => describe::unset(config, &self.key),
            None => config.clone(),
        }
    }

    /// The settings with any value, if it can be.
    pub fn write(&self, config: &Config, value: &str) -> Config {
        describe::set(config, &self.key, value).unwrap_or_else(|_| config.clone())
    }

    /// Yes or no, said with a switch.
    pub fn is_switch(&self) -> bool {
        let values: Vec<_> = self.answers().iter().map(|a| a.value.as_deref()).collect();
        values == [Some("true"), Some("false")]
    }
}

/// A title in the language in force.
pub fn in_ours([spanish, english]: [&'static str; 2]) -> &'static str {
    Lang::chosen().say(spanish, english)
}

pub fn part_title(part: Part) -> &'static str {
    PARTS
        .iter()
        .find(|p| p.0 == part)
        .map_or("", |p| in_ours(p.1))
}

/// The parts with something in them, in the order of the window.
pub fn parts() -> impl Iterator<Item = Part> {
    PARTS.iter().map(|p| p.0).filter(|p| has(*p))
}

/// In the order of the wizard.
pub fn asked() -> impl Iterator<Item = Part> {
    ASKED.iter().copied().filter(|p| has(*p))
}

fn has(part: Part) -> bool {
    part == Part::Pieces || settings().any(|s| s.part == part)
}

/// What there is to choose in a part.
pub fn asks(config: &Config, part: Part) -> Vec<Ask> {
    let mine = settings().filter(|s| s.part == part);
    mine.map(|s| Ask::of(s, config)).collect()
}

/// What there is to choose of a piece: what all of them have, the commands it
/// waits for, and its own options.
pub fn piece_asks(config: &Config, piece: Piece) -> Vec<Ask> {
    let what = kind(piece);
    let said = |key: &str| describe::get(config, &format!("piece.{}.{key}", piece.name()));
    let ask = |key: &str, title, answers: Vec<Answer>, shown| {
        let now = said(key);
        let now = answers.iter().position(|a| a.value == now).or_else(|| {
            answers
                .iter()
                .position(|a| a.value.is_none() && now.is_none())
        });
        Ask {
            key: format!("piece.{}.{key}", piece.name()),
            title,
            takes: What::Answers(answers),
            shown,
            first: true,
            now,
        }
    };
    let mut all = Vec::new();
    for option in what.options {
        let title = in_ours(option.title);
        let usual = |value: &str| (value != option.usual).then(|| value.to_owned());
        let answer = |value: &str, title: &str| Answer {
            value: usual(value),
            title: title.to_owned(),
        };
        let mut one = match option.takes {
            Takes::Flag => {
                let mut flag = ask(option.name, title, Vec::new(), Shown::Piece);
                let on = said(option.name).unwrap_or_else(|| option.usual.to_owned());
                flag.takes = What::Answers(
                    [("true", ["Sí", "Yes"]), ("false", ["No", "No"])]
                        .map(|(value, title)| Answer {
                            value: Some(value.to_owned()),
                            title: in_ours(title).to_owned(),
                        })
                        .to_vec(),
                );
                flag.now = Some(usize::from(on != "true"));
                flag
            }
            Takes::Names(names) => {
                let answers = names.iter().map(|name| answer(name, named(name))).collect();
                ask(option.name, title, answers, Shown::Piece)
            }
            Takes::Number(most) => {
                let mut number = ask(option.name, title, Vec::new(), Shown::Name);
                let now = said(option.name).and_then(|n| n.parse().ok());
                let now = now.or_else(|| option.usual.parse().ok()).unwrap_or(0);
                number.takes = What::Number(now, most);
                number
            }
            Takes::Text => {
                let mut text = ask(option.name, title, Vec::new(), Shown::Name);
                let now = said(option.name).unwrap_or_else(|| option.usual.to_owned());
                text.takes = What::Text(now);
                text
            }
        };
        one.key = format!("piece.{}.{}", piece.name(), option.name);
        all.push(one);
    }
    for setting in describe::OWN {
        let first = &setting.choices[0];
        let mut answers: Vec<Answer> = Vec::new();
        if setting.shown == Shown::Name {
            // The first one is what it is when nobody says it.
            answers.push(Answer {
                value: None,
                title: in_ours(first.title).to_owned(),
            });
        } else {
            answers.push(Answer {
                value: None,
                title: in_ours(["Suyo", "Its own"]).to_owned(),
            });
            answers.push(Answer {
                value: Some(first.value.to_owned()),
                title: in_ours(first.title).to_owned(),
            });
        }
        answers.extend(setting.choices[1..].iter().map(|choice| Answer {
            value: Some(choice.value.to_owned()),
            title: in_ours(choice.title).to_owned(),
        }));
        all.push(ask(
            setting.key,
            in_ours(setting.title),
            answers,
            setting.shown,
        ));
    }
    if !what.with.is_empty() {
        let answers = vec![
            Answer {
                value: None,
                title: what
                    .with
                    .iter()
                    .take(3)
                    .copied()
                    .collect::<Vec<_>>()
                    .join(" "),
            },
            Answer {
                value: Some(String::new()),
                title: in_ours(["Siempre", "Always"]).to_owned(),
            },
        ];
        all.push(ask("with", in_ours(["Con", "With"]), answers, Shown::Name));
    }
    all
}

/// What the values of the options of the pieces are called. A number is called
/// as it is.
const NAMES: &[(&str, [&str; 2])] = &[
    ("none", ["Nada", "None"]),
    ("auto", ["Automático", "Automatic"]),
    ("unique", ["Lo que la distingue", "What tells it apart"]),
    ("last", ["La última", "The last"]),
    ("middle", ["El medio", "The middle"]),
    ("both", ["Los dos", "Both"]),
    ("user", ["Usuario", "User"]),
    ("host", ["Host", "Host"]),
    ("home", ["Tu carpeta", "Your folder"]),
    ("project", ["El proyecto", "The project"]),
    ("percent", ["Porcentaje", "Percent"]),
    ("used", ["Usado", "Used"]),
    ("free", ["Libre", "Free"]),
    ("plain", ["Normal", "Plain"]),
    ("mark", ["Con marca", "With a mark"]),
    ("real", ["La real", "The real one"]),
    ("short", ["Corto", "Short"]),
    ("full", ["Completo", "Full"]),
    ("words", ["Con palabras", "In words"]),
    ("units", ["4m 12s", "4m 12s"]),
    ("clock", ["04:12", "04:12"]),
    ("dd/mm", ["día/mes", "day/month"]),
    ("mm/dd", ["mes/día", "month/day"]),
    ("yyyy-mm-dd", ["año-mes-día", "year-month-day"]),
];

fn named(value: &'static str) -> &'static str {
    let name = NAMES.iter().find(|n| n.0 == value);
    name.map_or(value, |n| in_ours(n.1))
}

/// The settings back to nosh's own in a part.
pub fn reset(config: &Config, part: Part) -> Config {
    let own = Config::default();
    let mut new = config.clone();
    match part {
        Part::Pieces => {
            describe::place(&mut new, None);
            new.prompt.own.clear();
        }
        Part::Shape => {
            new.prompt.layout = own.prompt.layout;
            new.prompt.reshape = own.prompt.reshape;
            new.prompt.mark = own.prompt.mark;
        }
        _ => {
            for setting in settings().filter(|s| s.part == part) {
                if let Some(value) = describe::get(&own, setting.key) {
                    new = describe::set(&new, setting.key, &value).unwrap_or(new);
                }
            }
        }
    }
    new
}

/// Whether there is something in a part that is not nosh's own.
pub fn changed(config: &Config, part: Part) -> bool {
    reset(config, part) != *config
}

// ------------------------------------------------------------ direct choices

/// What can go between two pieces, or before the command: some ready, and
/// whatever one writes. The values the engine has a name for go by it; the
/// others are text.
pub const DIVIDERS: &[&str] = &["space", ">", "❯", "bar", "slash", "dot"];
/// The same between two backgrounds, which can also end in each other.
pub const CUTS: &[&str] = &["space", "flat", "point", "round", "slant", "bar"];
pub const SIGNS: &[&str] = &["❯", ">", "$", "#", "λ", "none"];

/// What is drawn as one of the ready ones: whoever has it finds it chosen.
const ALIKE: &[(&str, &str)] = &[
    ("arrow", "❯"),
    ("|", "bar"),
    ("│", "bar"),
    ("/", "slash"),
    ("·", "dot"),
];

fn known(value: &str) -> &str {
    let same = ALIKE.iter().find(|a| a.0 == value);
    same.map_or(value, |a| a.1)
}

/// The choices of a key that takes a few values and any other text.
pub fn direct(config: &Config, key: &str, values: &[&str]) -> Option<Ask> {
    let setting = settings().find(|s| s.key == key)?;
    let now = describe::get(config, key);
    let title = |value: &str| {
        let known = setting.choices.iter().find(|c| c.value == value);
        known.map_or(value, |c| in_ours(c.title)).to_owned()
    };
    let answers: Vec<Answer> = values
        .iter()
        .map(|value| Answer {
            value: Some((*value).to_owned()),
            title: title(value),
        })
        .collect();
    let is = |a: &Answer| a.value == now;
    let like = |a: &Answer| {
        let now = now.as_deref().map(known);
        now.is_some() && a.value.as_deref() == now
    };
    let at = answers.iter().position(is);
    Some(Ask {
        now: at.or_else(|| answers.iter().position(like)),
        takes: What::Answers(answers),
        ..Ask::of(setting, config)
    })
}

/// The same key, as a field to write in: with what it has, when it is none of
/// the ready ones.
pub fn written(config: &Config, key: &str, values: &[&str]) -> Option<Ask> {
    let ask = direct(config, key, values)?;
    let now = describe::get(config, key).unwrap_or_default();
    let own = ask.now.is_none() && settings().all(|s| s.key != key || !named_in(s, &now));
    Some(Ask {
        takes: What::Text(if own { now } else { String::new() }),
        now: own.then_some(0),
        ..ask
    })
}

fn named_in(setting: &Setting, value: &str) -> bool {
    setting.choices.iter().any(|c| c.value == value)
}

/// A key that is any short text, as a field.
pub fn free(config: &Config, key: &str, title: [&'static str; 2]) -> Ask {
    let now = describe::get(config, key).filter(|now| now != "auto");
    Ask {
        key: key.to_owned(),
        title: in_ours(title),
        now: now.is_some().then_some(0),
        takes: What::Text(now.unwrap_or_default()),
        shown: Shown::Name,
        first: false,
    }
}

/// The color of what is not a piece: `joint-color` and `sign-color`.
pub fn color(config: &Config, key: &str) -> Option<Ask> {
    let now = describe::get(config, key).filter(|now| now != "auto");
    let own = describe::OWN.iter().find(|s| s.key == "color")?;
    let mut answers = vec![Answer {
        value: Some("auto".to_owned()),
        title: in_ours(["Suyo", "Its own"]).to_owned(),
    }];
    answers.extend(own.choices.iter().map(|choice| Answer {
        value: Some(choice.value.to_owned()),
        title: in_ours(choice.title).to_owned(),
    }));
    let at = match &now {
        None => Some(0),
        Some(_) => answers.iter().position(|a| a.value == now),
    };
    Some(Ask {
        key: key.to_owned(),
        title: "",
        takes: What::Answers(answers),
        shown: Shown::Name,
        first: false,
        now: at,
    })
}

/// The drawing of a piece: its own, none, or whatever one writes. The last one
/// is the field. `seen`: it has its own when nobody says anything.
pub fn icon(config: &Config, piece: Piece, seen: bool) -> [Ask; 2] {
    let key = format!("piece.{}.icon", piece.name());
    let now = describe::get(config, &key);
    let english = Lang::chosen() == Lang::En;
    let own = kind(piece)
        .icon
        .of(config.prompt.charset, english)
        .to_owned();
    // What it does by itself is not written.
    let value = |text: String, usual: bool| (!usual).then_some(text);
    let answers = vec![
        Answer {
            value: value(own, seen),
            title: in_ours(["Suyo", "Its own"]).to_owned(),
        },
        Answer {
            value: value(String::new(), !seen),
            title: in_ours(["Nada", "None"]).to_owned(),
        },
    ];
    let at = answers.iter().position(|a| a.value == now);
    let title = in_ours(["Ícono", "Icon"]);
    let ask = |takes, now| Ask {
        key: key.clone(),
        title,
        takes,
        shown: Shown::Name,
        first: true,
        now,
    };
    let text = now.filter(|_| at.is_none()).unwrap_or_default();
    let own = (!text.is_empty()).then_some(0);
    [ask(What::Answers(answers), at), ask(What::Text(text), own)]
}

// ---------------------------------------------------------------- pieces

/// The place of a side in what [`sides`] gives.
pub fn index(side: Side) -> usize {
    SIDES.iter().position(|s| s.0 == side).unwrap_or(0)
}

/// The sides there are with this look: four when the command has a line of
/// its own.
pub fn has_sides(config: &Config) -> usize {
    if config.prompt.shape().rows == Rows::One {
        2
    } else {
        4
    }
}

/// The pieces of each side, in their order and as they are drawn.
pub fn sides(config: &Config) -> [Vec<Piece>; 4] {
    let mut all: [Vec<Piece>; 4] = Default::default();
    for piece in config.prompt.wanted() {
        all[index(side(config, piece))].push(piece);
    }
    all
}

/// The rules of the drawing: in a single line there are only two sides, and
/// what comes and goes while one types cannot move the command.
fn side(config: &Config, piece: Piece) -> Side {
    let shape = config.prompt.shape();
    let one = shape.rows == Rows::One;
    let waits = piece::waits(&config.prompt, piece);
    let own = match shape.sides {
        Sides::Split => kind(piece).side,
        Sides::Left => Side::Left,
        Sides::Right => Side::Right,
    };
    match config.prompt.side(piece).unwrap_or(own) {
        Side::Left | Side::Before if one && waits => Side::Right,
        Side::Before if waits => Side::Beside,
        Side::Beside if one => Side::Right,
        Side::Before if one => Side::Left,
        side => side,
    }
}

/// The settings with a piece in another place: a side and how many are before
/// it there. `None` takes it out.
pub fn put(config: &Config, piece: Piece, to: Option<(usize, usize)>) -> Config {
    let mut all = sides(config);
    let from = all
        .iter()
        .enumerate()
        .find_map(|(n, side)| Some((n, side.iter().position(|p| *p == piece)?)));
    if let Some((side, at)) = from {
        all[side].remove(at);
    }
    if let Some((side, at)) = to {
        let side = &mut all[side.min(3)];
        side.insert(at.min(side.len()), piece);
    }
    if from == to {
        return config.clone();
    }
    let mut new = config.clone();
    describe::place(&mut new, Some(all));
    new
}

/// Where a piece that is out would go: at the end of its own side.
pub fn home(config: &Config, piece: Piece) -> (usize, usize) {
    let shape = config.prompt.shape();
    let side = match (shape.sides, kind(piece).side) {
        (Sides::Left, _) => 0,
        (Sides::Right, _) => 1,
        (_, side) => index(side) % 2,
    };
    // What comes and goes is only at the right.
    let waits = has_sides(config) == 2 && piece::waits(&config.prompt, piece);
    let side = if waits { 1 } else { side };
    (side, usize::MAX)
}

/// The groups with some piece in them, and their name.
pub const GROUPS: &[(Group, [&str; 2])] = &[
    (Group::Work, ["Pentest", "Pentest"]),
    (Group::Shell, ["Shell", "Shell"]),
    (Group::System, ["Sistema", "System"]),
    (Group::Git, ["Git", "Git"]),
    (Group::Language, ["Lenguajes", "Languages"]),
    (Group::Cloud, ["Nubes", "Clouds"]),
    (Group::Tool, ["Tareas", "Tasks"]),
];

pub fn groups() -> impl Iterator<Item = (Group, &'static str)> {
    let some = |group: Group| PIECES.iter().any(|p| kind(p.1).group == group);
    GROUPS
        .iter()
        .filter(move |g| some(g.0))
        .map(|g| (g.0, in_ours(g.1)))
}

/// The pieces that are out of the prompt: of a group, or the ones that sound
/// like what is being looked for, the most alike first.
pub fn spare(config: &Config, group: Option<Group>, search: &str) -> Vec<Piece> {
    let wanted = config.prompt.wanted();
    let words: Vec<String> = search.split_whitespace().map(plain).collect();
    let mut found: Vec<(usize, Piece)> = PIECES
        .iter()
        .map(|p| p.1)
        .filter(|p| !wanted.contains(p))
        .filter_map(|piece| {
            if words.is_empty() {
                let mine = group.is_none_or(|g| kind(piece).group == g);
                return mine.then_some((0, piece));
            }
            // As far as the word that is least alike; one that is not, none.
            let each = words.iter().map(|word| alike(piece, word));
            let far = each.collect::<Option<Vec<usize>>>()?.into_iter().max()?;
            Some((far, piece))
        })
        .collect();
    let place = |piece: Piece| GROUPS.iter().position(|g| g.0 == kind(piece).group);
    found.sort_by_key(|(far, piece)| (*far, place(*piece)));
    found.into_iter().map(|f| f.1).collect()
}

/// How far a piece is from a word, if it has something to do with it: 0 is its
/// very name, and then what starts with it, a word inside of its name that
/// does, what has it anywhere, and at the end the ones of the commands and the
/// group it has.
fn alike(piece: Piece, word: &str) -> Option<usize> {
    let what = kind(piece);
    let known = WORDS.iter().filter(|w| w.0 == piece);
    let mut known = known.flat_map(|w| w.1);
    let names: Vec<String> = [piece.name()]
        .into_iter()
        .chain(what.title)
        .map(plain)
        .collect();
    let any = |is: &dyn Fn(&str) -> bool| names.iter().any(|name| is(name));
    let starts = |name: &str| name.split([' ', '.', '-']).any(|w| w.starts_with(word));
    if any(&|name| name == word) {
        return Some(0);
    }
    if any(&|name| name.starts_with(word)) {
        return Some(1);
    }
    if any(&starts) {
        return Some(2);
    }
    if any(&|name| name.contains(word)) {
        return Some(3);
    }
    let group = GROUPS.iter().find(|g| g.0 == what.group);
    let mut others = what
        .with
        .iter()
        .chain(group.iter().flat_map(|g| &g.1))
        .map(|text| plain(text));
    if known.any(|other| plain(other).starts_with(word)) {
        return Some(3);
    }
    others.any(|text| text.starts_with(word)).then_some(4)
}

/// What somebody would write to look for a piece, besides its name.
const WORDS: &[(Piece, &[&str])] = &[
    (Piece::Dir, &["directorio", "ruta", "path", "pwd"]),
    (Piece::Git, &["branch", "repositorio", "cambios"]),
    (
        Piece::Vpn,
        &["tun0", "túnel", "tunnel", "openvpn", "htb", "lhost"],
    ),
    (
        Piece::Target,
        &["objetivo", "ip", "máquina", "víctima", "rhost"],
    ),
    (Piece::Time, &["reloj", "fecha", "clock", "date"]),
    (Piece::Took, &["tiempo", "tardó", "segundos", "elapsed"]),
    (
        Piece::Machine,
        &[
            "contenedor",
            "container",
            "ssh",
            "host",
            "usuario",
            "user",
            "exegol",
        ],
    ),
    (
        Piece::Result,
        &["error", "código", "salida", "status", "falló"],
    ),
    (Piece::Load, &["cpu", "procesador"]),
    (Piece::Ram, &["ram"]),
    (Piece::Disk, &["espacio", "almacenamiento"]),
    (Piece::Ip, &["red", "internet", "lan"]),
    (Piece::Wifi, &["red", "internet", "ssid", "inalámbrica"]),
    (Piece::Proxy, &["red", "internet", "burp"]),
    (Piece::Docker, &["contenedor", "container"]),
    (Piece::Jobs, &["procesos", "segundo plano"]),
    (Piece::Kube, &["k8s"]),
    (Piece::Python, &["venv", "virtualenv"]),
    (Piece::Listener, &["reverse shell", "netcat", "nc"]),
    (Piece::Android, &["celular", "teléfono", "adb"]),
    (Piece::Text, &["nota", "variable"]),
    (Piece::Identity, &["usuario", "credenciales", "login"]),
    (Piece::Ticket, &["kerberos"]),
];

/// Without capitals nor accents.
fn plain(text: &str) -> String {
    let letter = |c: char| match c {
        'á' => 'a',
        'é' => 'e',
        'í' => 'i',
        'ó' => 'o',
        'ú' | 'ü' => 'u',
        'ñ' => 'n',
        c => c,
    };
    text.to_lowercase().chars().map(letter).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Piece::{Dir, Git, Machine, Result, Target, Time, Vpn};
    use nosh_config::section::Layout;

    /// Everything one reads is in Spanish, and in English for who asks for it.
    /// These are names, or the same word in both.
    #[test]
    fn each_language_has_its_own_words() {
        const ALIKE: &[&str] = &[
            "nosh",
            "nosbar",
            "Catppuccin",
            "Dracula",
            "Gruvbox",
            "Nord",
            "Tokyo Night",
            "Nerd Font",
            "Nerd Font 2",
            "Unicode",
            "ASCII",
            "LS_COLORS",
            "Git",
            "Shell",
            "Pentest",
            "lsd",
            "bat",
            "ls",
            "ll",
            "la",
            "lt",
            "cat",
            "4.2 KB",
            "4.2K",
            "4m 12s",
            "Host",
            "No",
            "Mono",
            "Magenta",
            "Error",
            "Logo",
            "Color",
            "Terminal",
        ];
        let choices = |setting: &Setting| {
            let all = setting.choices.iter().map(|c| c.title);
            all.chain([setting.title]).collect::<Vec<_>>()
        };
        let mut all: Vec<[&str; 2]> = settings().flat_map(choices).collect();
        all.extend(describe::OWN.iter().flat_map(choices));
        all.extend(NAMES.iter().map(|n| n.1));
        all.extend(GROUPS.iter().map(|g| g.1));
        all.extend(PARTS.iter().map(|p| p.1));
        let mut same: Vec<&str> = all
            .iter()
            .filter(|[es, en]| es == en)
            .map(|t| t[0])
            .collect();
        // A sign, a number or a time has no language.
        same.retain(|t| t.chars().any(char::is_alphabetic) && !ALIKE.contains(t));
        assert!(same.is_empty(), "{same:?}");
    }

    #[test]
    fn a_piece_goes_where_it_is_taken() {
        let own = Config::default();
        assert_eq!(sides(&own)[0], [Machine, Dir, Git]);
        assert_eq!(sides(&own)[1], [Result, Vpn, Target]);
        // The second arrangement, by hand: the tunnel at the left, before git.
        let new = put(&own, Vpn, Some((0, 2)));
        assert_eq!(sides(&new)[0], [Machine, Dir, Vpn, Git]);
        assert_eq!(sides(&new)[1], [Result, Target]);
        assert!(describe::ARRANGEMENTS[1].is(&new));
        let new = put(&new, Git, None);
        assert_eq!(sides(&new)[0], [Machine, Dir, Vpn]);
        assert!(!new.prompt.wanted().contains(&Git));
        assert!(spare(&new, Some(Group::Git), "").contains(&Git));
        let (side, at) = home(&new, Time);
        let new = put(&new, Time, Some((side, at)));
        assert_eq!(sides(&new)[1], [Result, Target, Time]);
        assert_eq!(put(&new, Time, Some((1, 2))), new, "it did not move");
    }

    #[test]
    fn the_line_of_the_command_has_its_own_sides() {
        let mut config = Config::default();
        assert_eq!(has_sides(&config), 2);
        config.prompt.take(Layout::Islands);
        assert_eq!(has_sides(&config), 4);
        let new = put(&config, Target, Some((3, 0)));
        assert_eq!(sides(&new)[3], [Target]);
        // In a single line it is at the right again.
        let mut one = new.clone();
        one.prompt.take(Layout::Classic);
        assert!(sides(&one)[1].contains(&Target));
    }

    #[test]
    fn a_few_ready_and_any_other_text() {
        let own = Config::default();
        let between = direct(&own, "joint", DIVIDERS).unwrap();
        assert_eq!(between.now, Some(0));
        let bar = between.answer(&own, 3);
        assert_eq!(describe::get(&bar, "joint").as_deref(), Some("bar"));
        assert_eq!(direct(&bar, "joint", DIVIDERS).unwrap().now, Some(3));
        let field = written(&bar, "joint", DIVIDERS).unwrap();
        assert_eq!(field.takes, What::Text(String::new()));
        let typed = field.write(&own, "::");
        assert_eq!(direct(&typed, "joint", DIVIDERS).unwrap().now, None);
        let field = written(&typed, "joint", DIVIDERS).unwrap();
        assert_eq!(field.takes, What::Text("::".to_owned()));
        // The one of the engine and the one that is written are seen the same.
        assert_eq!(direct(&own, "sign", SIGNS).unwrap().now, Some(0));
        assert_eq!(written(&own, "sign", SIGNS).unwrap().now, None);
        // Every shape the engine has a name for is one of them, with a
        // background or without it.
        for setting in settings().filter(|s| s.key == "joint" || s.key == "sign") {
            let ready = if setting.key == "joint" {
                [DIVIDERS, CUTS].concat()
            } else {
                SIGNS.to_vec()
            };
            for choice in setting.choices {
                assert!(ready.contains(&known(choice.value)), "{}", choice.value);
            }
        }
    }

    #[test]
    fn the_drawing_of_a_piece_is_its_own_none_or_any() {
        let own = Config::default();
        for seen in [true, false] {
            let [ready, _] = icon(&own, Vpn, seen);
            assert_eq!(
                ready.now,
                Some(usize::from(!seen)),
                "what it does by itself"
            );
            for at in 0..2 {
                let new = ready.answer(&own, at);
                assert_eq!(icon(&new, Vpn, seen)[0].now, Some(at));
            }
        }
        let new = icon(&own, Vpn, true)[1].write(&own, "@");
        assert_eq!(icon(&new, Vpn, true)[0].now, None);
        assert_eq!(icon(&new, Vpn, true)[1].takes, What::Text("@".to_owned()));
    }

    #[test]
    fn everything_can_be_answered_and_goes_back() {
        let own = Config::default();
        for part in parts().filter(|p| *p != Part::Pieces) {
            for ask in asks(&own, part) {
                assert!(ask.now.is_some(), "{}", ask.key);
                for at in 0..ask.answers().len() {
                    let new = ask.answer(&own, at);
                    assert_eq!(reset(&new, part), own, "{} {at}", ask.key);
                    assert_eq!(changed(&new, part), new != own);
                }
            }
        }
        for (name, piece) in PIECES {
            for ask in piece_asks(&own, *piece) {
                for at in 0..ask.answers().len() {
                    let new = ask.answer(&own, at);
                    let again = piece_asks(&new, *piece);
                    let same = again.iter().find(|a| a.key == ask.key).unwrap();
                    assert_eq!(same.now, Some(at), "{name}: {} {at}", ask.key);
                    assert_eq!(reset(&new, Part::Pieces), own);
                }
            }
        }
    }

    #[test]
    fn no_value_is_seen_as_it_is_written() {
        for (name, piece) in PIECES {
            for option in kind(*piece).options {
                let Takes::Names(values) = option.takes else {
                    continue;
                };
                for value in values {
                    let known = NAMES.iter().any(|n| n.0 == *value);
                    let number = value.parse::<u32>().is_ok();
                    assert!(known || number, "{name}.{} = {value}", option.name);
                }
            }
        }
    }

    #[test]
    fn what_is_looked_for_is_found() {
        let config = Config::default();
        let found = |text| spare(&config, Some(Group::Git), text);
        assert_eq!(found("hora"), [Time]);
        // Its very name goes before the ones that start with it.
        for text in ["time", "TIME", " Time "] {
            assert_eq!(found(text)[..2], [Time, Piece::Timew], "{text}");
        }
        assert_eq!(found("go")[0], Piece::Go);
        assert_eq!(
            found("tim")[..2],
            [Time, Piece::Timew],
            "both start with it"
        );
        // Then a word of the name, and at the end what it is seen with.
        assert_eq!(found("proy")[0], Piece::Package);
        assert_eq!(found("kubectl")[0], Piece::Kube);
        // And by what somebody who does not know its name would write.
        for (text, piece) in [
            ("hora", Time),
            ("reloj", Time),
            ("fecha", Time),
            ("cpu", Piece::Load),
            ("bateria", Piece::Battery),
            ("docker", Piece::Docker),
            ("tiempo", Piece::Took),
        ] {
            assert_eq!(found(text)[0], piece, "{text}");
        }
        let mut none = config.clone();
        none.prompt.pieces.clear();
        for (text, piece) in [
            ("contenedor", Machine),
            ("ssh", Machine),
            ("maquina", Machine),
            ("ip", Vpn),
            ("ip", Target),
            ("ip", Piece::Ip),
            ("internet", Piece::Wifi),
            ("usuario", Machine),
            ("error", Result),
        ] {
            assert!(spare(&none, None, text).contains(&piece), "{text}");
        }
        let system = found("sistema");
        assert!(system.contains(&Time) && system.iter().all(|p| kind(*p).group == Group::System));
        // Two words, in any order.
        assert_eq!(found("cloud google")[0], found("google cloud")[0]);
        assert_eq!(found("google cloud")[0], Piece::Gcloud);
        assert!(found("nothing like it").is_empty());
        assert!(!spare(&config, None, "").contains(&Dir), "it is in already");
        // Every one of them is the first when its name is written.
        for (name, piece) in PIECES.iter().filter(|p| !Piece::USUAL.contains(&p.1)) {
            assert_eq!(found(name)[0], *piece, "{name}");
        }
    }
}
