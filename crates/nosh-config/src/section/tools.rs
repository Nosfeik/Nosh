//! The programs that wear the palette: `lsd` and `bat`, and `LS_COLORS` for
//! everything else that reads it.
//!
//! What is `auto` is left to each program and to the settings you have for it:
//! nosh only changes what is said here, and never in their files.

use super::{INVALID, Reader, Section, flatten, set, set_name, set_texts};
use crate::describe::{Choice, Part, Setting, Shown};
use crate::{Problem, icons};
use std::collections::BTreeMap;
use toml_edit::{Array, Item, Table};

/// `list-colors = `
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Paint {
    /// Each column has its hues.
    #[default]
    Vivid,
    /// Only the names have them; the columns are told by their lightness.
    Soft,
}

pub const PAINT: &[(&str, Paint)] = &[("vivid", Paint::Vivid), ("soft", Paint::Soft)];

/// `list-icons = `
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListIcons {
    #[default]
    Auto,
    Nerd,
    Unicode,
    None,
}

pub const LIST_ICONS: &[(&str, ListIcons)] = &[
    ("auto", ListIcons::Auto),
    ("nerd", ListIcons::Nerd),
    ("unicode", ListIcons::Unicode),
    ("none", ListIcons::None),
];

/// A column of a long listing, by the name `lsd` has for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Permission,
    User,
    Group,
    Size,
    Date,
    Git,
    Links,
    Inode,
    Name,
}

pub const COLUMNS: &[(&str, Column)] = &[
    ("permission", Column::Permission),
    ("user", Column::User),
    ("group", Column::Group),
    ("size", Column::Size),
    ("date", Column::Date),
    ("git", Column::Git),
    ("links", Column::Links),
    ("inode", Column::Inode),
    ("name", Column::Name),
];

/// `list-columns = `: some with a name, or the ones you write.
pub const COLUMN_SETS: &[(&str, &[Column])] = &[
    ("auto", &[]),
    (
        "full",
        &[
            Column::Permission,
            Column::User,
            Column::Group,
            Column::Size,
            Column::Date,
            Column::Name,
        ],
    ),
    (
        "short",
        &[Column::Permission, Column::Size, Column::Date, Column::Name],
    ),
    (
        "git",
        &[
            Column::Permission,
            Column::User,
            Column::Size,
            Column::Date,
            Column::Git,
            Column::Name,
        ],
    ),
    ("tiny", &[Column::Size, Column::Name]),
];

/// `list-order = `
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Order {
    #[default]
    Auto,
    Name,
    Time,
    Size,
    Extension,
}

pub const ORDER: &[(&str, Order)] = &[
    ("auto", Order::Auto),
    ("name", Order::Name),
    ("time", Order::Time),
    ("size", Order::Size),
    ("extension", Order::Extension),
];

/// `list-folders = `
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Folders {
    #[default]
    Auto,
    First,
    Last,
    Mixed,
}

pub const FOLDERS: &[(&str, Folders)] = &[
    ("auto", Folders::Auto),
    ("first", Folders::First),
    ("last", Folders::Last),
    ("mixed", Folders::Mixed),
];

/// `list-date = `
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListDate {
    #[default]
    Auto,
    /// `2026-12-27 12:15`
    Iso,
    Relative,
    /// `Sun Dec 27 12:15:03 2026`
    Whole,
}

pub const LIST_DATE: &[(&str, ListDate)] = &[
    ("auto", ListDate::Auto),
    ("iso", ListDate::Iso),
    ("relative", ListDate::Relative),
    ("whole", ListDate::Whole),
];

/// `list-size = `
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ListSize {
    #[default]
    Auto,
    /// `4.2 KB`
    Whole,
    /// `4.2K`
    Short,
    Bytes,
}

pub const LIST_SIZE: &[(&str, ListSize)] = &[
    ("auto", ListSize::Auto),
    ("whole", ListSize::Whole),
    ("short", ListSize::Short),
    ("bytes", ListSize::Bytes),
];

/// What `bat` has around a file: yes, no, or as you have it.
pub type Maybe = Option<bool>;

pub const MAYBE: &[(&str, Maybe)] = &[("auto", None), ("true", Some(true)), ("false", Some(false))];

/// `bat-wrap = `
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Wrap {
    #[default]
    Auto,
    Yes,
    No,
}

pub const WRAP: &[(&str, Wrap)] = &[
    ("auto", Wrap::Auto),
    ("true", Wrap::Yes),
    ("false", Wrap::No),
];

/// `bat-paging = `
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Paging {
    #[default]
    Auto,
    Always,
    Never,
}

pub const PAGING: &[(&str, Paging)] = &[
    ("auto", Paging::Auto),
    ("always", Paging::Always),
    ("never", Paging::Never),
];

/// `alias-ls = `...: whether nosh makes it, where you have none.
pub const ALIASES: &[&str] = &["ls", "ll", "la", "lt", "cat"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tools {
    pub lsd: bool,
    pub bat: bool,
    /// `LS_COLORS`, for the menus of zsh, `tree`, `fd` and GNU `ls`.
    pub ls_colors: bool,
    pub paint: Paint,
    pub icons: ListIcons,
    /// `[list.icons]`: the drawing of a name or of an extension, `*.nessus`,
    /// as [`crate::Icons`] reads it.
    pub drawn: BTreeMap<String, String>,
    /// Empty: the ones `lsd` has now.
    pub columns: Vec<Column>,
    pub order: Order,
    pub folders: Folders,
    pub date: ListDate,
    pub size: ListSize,
    pub header: Maybe,
    pub numbers: Maybe,
    pub grid: Maybe,
    /// The name of the file, over it.
    pub title: Maybe,
    pub changes: Maybe,
    pub wrap: Wrap,
    pub paging: Paging,
    /// In the order of [`ALIASES`].
    pub aliases: [bool; ALIASES.len()],
}

impl Default for Tools {
    fn default() -> Self {
        Self {
            lsd: true,
            bat: true,
            ls_colors: true,
            paint: Paint::default(),
            icons: ListIcons::default(),
            drawn: BTreeMap::new(),
            columns: Vec::new(),
            order: Order::default(),
            folders: Folders::default(),
            date: ListDate::default(),
            size: ListSize::default(),
            header: None,
            numbers: None,
            grid: None,
            title: None,
            changes: None,
            wrap: Wrap::default(),
            paging: Paging::default(),
            aliases: [false; ALIASES.len()],
        }
    }
}

impl Tools {
    /// The aliases that are wanted.
    pub fn wanted(&self) -> impl Iterator<Item = &'static str> {
        let on = ALIASES.iter().zip(self.aliases);
        on.filter(|(_, on)| *on).map(|(name, _)| *name)
    }
}

/// A file says `true`, a shell's variable says `"true"`, `"1"` or `"on"`.
fn maybe(value: &toml_edit::Value) -> Option<Maybe> {
    if let Some(yes) = value.as_bool() {
        return Some(Some(yes));
    }
    match value.as_str()? {
        "1" | "on" | "yes" => Some(Some(true)),
        "0" | "off" | "no" => Some(Some(false)),
        text => MAYBE.iter().find(|m| m.0 == text).map(|m| m.1),
    }
}

/// Texts as they are, and yes or no as TOML writes it.
fn put<T: PartialEq + Copy>(root: &mut Table, key: &str, names: &[(&str, T)], new: T, before: T) {
    if new == before {
        return;
    }
    match names.iter().find(|n| n.1 == new).map(|n| n.0) {
        Some("true") => set(root, key, true),
        Some("false") => set(root, key, false),
        Some(name) => set(root, key, name),
        None => {}
    }
}

/// `git`, or `size,name`: a name of [`COLUMN_SETS`], or the columns.
fn columns(value: &toml_edit::Value) -> Option<Vec<Column>> {
    let one = |text: &str| COLUMNS.iter().find(|c| c.0 == text).map(|c| c.1);
    let mut found: Vec<Column> = match value.as_str() {
        Some(text) => {
            if let Some((_, set)) = COLUMN_SETS.iter().find(|s| s.0 == text) {
                return Some(set.to_vec());
            }
            let words = text.split([',', ' ']).filter(|w| !w.is_empty());
            words.map(one).collect::<Option<_>>()?
        }
        None => {
            let all = value.as_array()?.iter();
            all.map(|v| one(v.as_str()?)).collect::<Option<_>>()?
        }
    };
    if found.is_empty() {
        return None;
    }
    // Without names there is nothing to look at.
    if !found.contains(&Column::Name) {
        found.push(Column::Name);
    }
    Some(found)
}

/// The table is inside another: `list-icons` is already the setting of what
/// they are drawn with.
fn drawn(keys: &mut Reader<'_>, last: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut found = match keys.over {
        true => last.clone(),
        false => BTreeMap::new(),
    };
    let Some(table) = keys.table.get("list").and_then(Item::as_table_like) else {
        return found;
    };
    let mut each = |name: &str, item: &Item| {
        let Some(own) = name.strip_prefix("icons.") else {
            return;
        };
        let checked = match item.as_str() {
            Some(text) => icons::check(own, text).map(|()| text),
            None => Err(INVALID),
        };
        // `Dev` and `dev` are one name for `lsd`: the last one said stays.
        let same = |name: &String| name.to_lowercase() == own.to_lowercase();
        match checked {
            Ok(text) => {
                found.retain(|name, _| !same(name));
                found.insert(own.to_owned(), text.to_owned());
            }
            Err(reason) => {
                let key = format!("list.{name}");
                keys.problems.push(Problem::new(&key, reason, item.span()));
                if let Some(good) = last.get(own) {
                    found.insert(own.to_owned(), good.clone());
                }
            }
        }
    };
    for (name, item) in table.iter() {
        flatten(name, item, &mut each);
    }
    found
}

impl Section for Tools {
    fn read(keys: &mut Reader<'_>, last: &Self) -> Self {
        let mut some = |key: &str, last: Maybe| keys.get(key, None, &last, maybe);
        let (header, numbers, grid, title, changes) = (
            some("list-header", last.header),
            some("bat-numbers", last.numbers),
            some("bat-grid", last.grid),
            some("bat-title", last.title),
            some("bat-changes", last.changes),
        );
        let wrap = keys.get("bat-wrap", Wrap::Auto, &last.wrap, |value| {
            Some(match maybe(value)? {
                None => Wrap::Auto,
                Some(true) => Wrap::Yes,
                Some(false) => Wrap::No,
            })
        });
        Self {
            lsd: keys.bool("lsd", true, last.lsd),
            bat: keys.bool("bat", true, last.bat),
            ls_colors: keys.bool("ls-colors", true, last.ls_colors),
            paint: keys.name("list-colors", PAINT, last.paint),
            icons: keys.name("list-icons", LIST_ICONS, last.icons),
            drawn: drawn(keys, &last.drawn),
            columns: keys.get("list-columns", Vec::new(), &last.columns, columns),
            order: keys.name("list-order", ORDER, last.order),
            folders: keys.name("list-folders", FOLDERS, last.folders),
            date: keys.name("list-date", LIST_DATE, last.date),
            size: keys.name("list-size", LIST_SIZE, last.size),
            header,
            numbers,
            grid,
            title,
            changes,
            wrap,
            paging: keys.name("bat-paging", PAGING, last.paging),
            aliases: std::array::from_fn(|at| {
                keys.bool(&format!("alias-{}", ALIASES[at]), false, last.aliases[at])
            }),
        }
    }

    fn write(&self, before: &Self, root: &mut Table) {
        let yes = |root: &mut Table, key: &str, new: bool, before: bool| {
            if new != before {
                set(root, key, new);
            }
        };
        yes(root, "lsd", self.lsd, before.lsd);
        yes(root, "bat", self.bat, before.bat);
        yes(root, "ls-colors", self.ls_colors, before.ls_colors);
        set_name(root, "list-colors", PAINT, self.paint, before.paint);
        set_name(root, "list-icons", LIST_ICONS, self.icons, before.icons);
        if self.drawn != before.drawn {
            let hidden = || {
                let mut table = Table::new();
                table.set_implicit(true);
                Item::Table(table)
            };
            let list = root.entry("list").or_insert_with(hidden);
            if let Some(list) = list.as_table_like_mut() {
                set_texts(list, "icons", &self.drawn, &before.drawn);
            }
        }
        if self.columns != before.columns {
            match COLUMN_SETS.iter().find(|s| s.1 == self.columns) {
                Some((name, _)) => set(root, "list-columns", *name),
                None => {
                    let named = |c: &Column| COLUMNS.iter().find(|n| n.1 == *c).map(|n| n.0);
                    let all: Array = self.columns.iter().filter_map(named).collect();
                    set(root, "list-columns", all);
                }
            }
        }
        set_name(root, "list-order", ORDER, self.order, before.order);
        set_name(root, "list-folders", FOLDERS, self.folders, before.folders);
        set_name(root, "list-date", LIST_DATE, self.date, before.date);
        set_name(root, "list-size", LIST_SIZE, self.size, before.size);
        put(root, "list-header", MAYBE, self.header, before.header);
        put(root, "bat-numbers", MAYBE, self.numbers, before.numbers);
        put(root, "bat-grid", MAYBE, self.grid, before.grid);
        put(root, "bat-title", MAYBE, self.title, before.title);
        put(root, "bat-changes", MAYBE, self.changes, before.changes);
        put(root, "bat-wrap", WRAP, self.wrap, before.wrap);
        set_name(root, "bat-paging", PAGING, self.paging, before.paging);
        for (at, name) in ALIASES.iter().enumerate() {
            let key = format!("alias-{name}");
            yes(root, &key, self.aliases[at], before.aliases[at]);
        }
    }
}

const YES: &[Choice] = &[
    Choice::new("true", ["Sí", "Yes"]),
    Choice::new("false", ["No", "No"]),
];

const AUTO_YES: &[Choice] = &[
    Choice::new("auto", ["Como lo tengas", "As you have it"]),
    Choice::new("true", ["Sí", "Yes"]),
    Choice::new("false", ["No", "No"]),
];

const fn tool(
    key: &'static str,
    title: [&'static str; 2],
    choices: &'static [Choice],
    first: bool,
) -> Setting {
    Setting {
        key,
        part: Part::Tools,
        title,
        choices,
        // What to draw beside each one is said by `nosh_tools::shown`.
        shown: Shown::Swatch,
        first,
    }
}

/// The page of the tools, in the order it is offered.
pub const SETTINGS: &[Setting] = &[
    tool("lsd", ["lsd", "lsd"], YES, true),
    tool("bat", ["bat", "bat"], YES, true),
    tool("ls-colors", ["LS_COLORS", "LS_COLORS"], YES, true),
    tool(
        "list-colors",
        ["Colores de la lista", "Colors of the list"],
        &[
            Choice::new("vivid", ["Vivos", "Vivid"]),
            Choice::new("soft", ["Suaves", "Soft"]),
        ],
        true,
    ),
    tool(
        "list-icons",
        ["Íconos", "Icons"],
        &[
            Choice::new("auto", ["Automáticos", "Automatic"]),
            Choice::new("nerd", ["Nerd Font", "Nerd Font"]),
            Choice::new("unicode", ["Unicode", "Unicode"]),
            Choice::new("none", ["Ninguno", "None"]),
        ],
        true,
    ),
    tool(
        "list-columns",
        ["Columnas", "Columns"],
        &[
            Choice::new("auto", ["Como las tengas", "As you have them"]),
            Choice::new("full", ["Todas", "All"]),
            Choice::new("short", ["Sin dueño", "Without owner"]),
            Choice::new("git", ["Con git", "With git"]),
            Choice::new("tiny", ["Tamaño y nombre", "Size and name"]),
        ],
        true,
    ),
    tool(
        "list-order",
        ["Orden", "Order"],
        &[
            Choice::new("auto", ["Como lo tengas", "As you have it"]),
            Choice::new("name", ["Nombre", "Name"]),
            Choice::new("time", ["Fecha", "Date"]),
            Choice::new("size", ["Tamaño", "Size"]),
            Choice::new("extension", ["Extensión", "Extension"]),
        ],
        false,
    ),
    tool(
        "list-folders",
        ["Carpetas", "Folders"],
        &[
            Choice::new("auto", ["Como las tengas", "As you have them"]),
            Choice::new("first", ["Primero", "First"]),
            Choice::new("last", ["Al final", "Last"]),
            Choice::new("mixed", ["Revueltas", "Mixed"]),
        ],
        false,
    ),
    tool(
        "list-date",
        ["Fecha", "Date"],
        &[
            Choice::new("auto", ["Como la tengas", "As you have it"]),
            Choice::new("iso", ["2026-12-27 12:15", "2026-12-27 12:15"]),
            Choice::new("relative", ["Hace cuánto", "How long ago"]),
            Choice::new("whole", ["Completa", "Whole"]),
        ],
        false,
    ),
    tool(
        "list-size",
        ["Tamaño", "Size"],
        &[
            Choice::new("auto", ["Como lo tengas", "As you have it"]),
            Choice::new("whole", ["4.2 KB", "4.2 KB"]),
            Choice::new("short", ["4.2K", "4.2K"]),
            Choice::new("bytes", ["4301", "4301"]),
        ],
        false,
    ),
    tool("list-header", ["Encabezado", "Header"], AUTO_YES, false),
    tool("bat-numbers", ["Números", "Numbers"], AUTO_YES, true),
    tool("bat-grid", ["Cuadrícula", "Grid"], AUTO_YES, true),
    tool(
        "bat-title",
        ["Nombre del archivo", "File name"],
        AUTO_YES,
        true,
    ),
    tool(
        "bat-changes",
        ["Cambios de git", "Git changes"],
        AUTO_YES,
        false,
    ),
    tool(
        "bat-wrap",
        ["Partir renglones", "Wrap lines"],
        AUTO_YES,
        false,
    ),
    tool(
        "bat-paging",
        ["Paginar", "Paging"],
        &[
            Choice::new("auto", ["Como lo tengas", "As you have it"]),
            Choice::new("always", ["Siempre", "Always"]),
            Choice::new("never", ["Nunca", "Never"]),
        ],
        false,
    ),
    tool("alias-ls", ["ls", "ls"], YES, false),
    tool("alias-ll", ["ll", "ll"], YES, false),
    tool("alias-la", ["la", "la"], YES, false),
    tool("alias-lt", ["lt", "lt"], YES, false),
    tool("alias-cat", ["cat", "cat"], YES, false),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Config, File};
    use std::collections::BTreeMap;
    use std::path::Path;

    fn with(key: &str, value: &str) -> Config {
        let one = BTreeMap::from([(key.to_owned(), value.to_owned())]);
        Config::default().with(&one)
    }

    #[test]
    fn every_choice_is_read_and_written() {
        for setting in SETTINGS {
            let mut seen = Vec::new();
            for choice in setting.choices {
                let config = with(setting.key, choice.value);
                let what = format!("{} = {}", setting.key, choice.value);
                assert!(!seen.contains(&config.tools), "{what} is another one");
                // Through a file, and back.
                let mut file = File::of(Path::new("x"), "").unwrap();
                file.update(|c| *c = config.clone());
                let again = File::of(Path::new("x"), &file.text()).unwrap();
                assert!(again.problems().is_empty(), "{what}: {}", file.text());
                assert_eq!(again.config().tools, config.tools, "{what}");
                seen.push(config.tools);
            }
            // The first one, or yes, is what there is without saying it.
            assert!(seen.contains(&Tools::default()), "{}", setting.key);
        }
    }

    #[test]
    fn a_drawing_for_a_name() {
        let text = "\
lsd = true

[list.icons]
Finanzas = \"loot\" # mine
notas.md = \"λ\"
\"*.nessus\" = \"scans\"
Dev = \"plaid\"
";
        let mut file = File::of(Path::new("x"), text).unwrap();
        let said: Vec<String> = file.problems().iter().map(ToString::to_string).collect();
        let why = "no es un ícono ni el nombre de algo que ya tenga uno, como loot";
        assert_eq!(said, [format!("7: list.icons.Dev: {why}")]);
        let names = |c: &Config| c.tools.drawn.keys().cloned().collect::<Vec<_>>();
        assert_eq!(names(file.config()), ["*.nessus", "Finanzas", "notas.md"]);
        // Another way to write the same name takes its place.
        let set = |c: &mut Config, key: &str, value: &str| {
            *c = crate::describe::set(c, key, value).unwrap();
        };
        file.update(|c| {
            set(c, "list.icons.notas.md", "hashes");
            set(c, "list.icons.finanzas", "🏦");
            set(c, "list.icons..ssh", "creds");
        });
        let want = "\
lsd = true

[list.icons]
\"*.nessus\" = \"scans\"
Dev = \"plaid\"
\".ssh\" = \"creds\"
finanzas = \"🏦\"
\"notas.md\" = \"hashes\"
";
        assert_eq!(file.text(), want);
        assert!(file.unset("list.icons.notas.md") && file.unset("list.icons.*.nessus"));
        assert_eq!(names(file.config()), [".ssh", "finanzas"]);
        // From nothing, and inside a line.
        let mut file = File::of(Path::new("x"), "").unwrap();
        file.update(|c| set(c, "list.icons.Dev", "go"));
        assert_eq!(file.text(), "[list.icons]\nDev = \"go\"\n");
        let mut file = File::of(Path::new("x"), "list = { icons = { a = \"go\" } }\n").unwrap();
        file.update(|c| set(c, "list.icons.Dev", "go"));
        let again = File::of(Path::new("x"), &file.text()).unwrap();
        assert_eq!(names(again.config()), ["Dev", "a"]);
    }

    #[test]
    fn columns_of_your_own_always_have_the_name() {
        let own = with("list-columns", "size,git").tools.columns;
        assert_eq!(own, [Column::Size, Column::Git, Column::Name]);
        let wrong = with("list-columns", "size,plaid").tools.columns;
        assert!(wrong.is_empty(), "the last good one stays");
    }

    #[test]
    fn aliases_are_off_until_somebody_asks_for_each_one() {
        assert_eq!(Tools::default().wanted().count(), 0);
        let mut config = Config::default();
        for name in ALIASES {
            config = config.with(&BTreeMap::from([(format!("alias-{name}"), "1".to_owned())]));
        }
        assert!(config.tools.wanted().eq(ALIASES.iter().copied()));
        let one = BTreeMap::from([("alias-cat".to_owned(), "0".to_owned())]);
        let tools = config.with(&one).tools;
        assert_eq!(tools.wanted().collect::<Vec<_>>(), ["ls", "ll", "la", "lt"]);
    }
}
