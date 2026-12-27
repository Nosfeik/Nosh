//! `bat` in nosh's palette.
//!
//! `bat` only knows a theme by its name, and only from its cache: there is no
//! way to give it a file. So nosh has a cache of its own, made by `bat cache
//! --build` from the theme written here, and `BAT_CACHE_PATH` says where it
//! is for that command only. Yours is not touched.

use crate::wear::{Role, Wear};
use nosh_config::section::tools::{Paging, Tools, Wrap};
use nosh_config::{Color, Style};

/// The name of the theme in nosh's cache.
pub const NAME: &str = "nosh";

/// The scopes of each role, from the general to the particular: with two that
/// match, the longest wins.
const SCOPES: &[(Role, &str)] = &[
    (
        Role::Comment,
        "comment, punctuation.definition.comment, markup.quote",
    ),
    (
        Role::Keyword,
        "keyword, storage, variable.language.this, variable.language.self, support.constant.handlebars",
    ),
    (
        Role::Command,
        "entity.name.function, support.function, variable.function, entity.name.tag, markup.heading, entity.name.section, meta.preprocessor",
    ),
    (
        Role::String,
        "string, punctuation.definition.string, string.unquoted, meta.string, markup.raw, markup.inserted.string",
    ),
    (
        Role::Escape,
        "constant.character.escape, string.regexp constant",
    ),
    (
        Role::Number,
        "constant, constant.numeric, constant.language, support.constant",
    ),
    (
        Role::Variable,
        "source.shell variable.other.readwrite, source.shell punctuation.definition.variable, source.shell variable.language, source.php variable.other, source.perl variable.other, source.ruby variable.other.readwrite.instance, meta.interpolation variable.other.readwrite.shell, variable.other.environment",
    ),
    (
        Role::Key,
        "variable.parameter.option, punctuation.definition.parameter, entity.other.attribute-name, meta.mapping.key string, meta.mapping.key punctuation.definition.string, support.type.property-name, entity.name.tag.yaml, entity.name.tag.toml, source.ini keyword.other.definition, source.css support.type",
    ),
    (
        Role::Type,
        "entity.name.type, entity.name.class, entity.name.struct, entity.name.enum, entity.name.namespace, entity.other.inherited-class, support.type, support.class, markup.underline.link, markup.inserted",
    ),
    (
        Role::Sign,
        "keyword.operator, source.shell punctuation.section, source.shell punctuation.separator, source.shell punctuation.terminator",
    ),
    (
        Role::Mark,
        "punctuation.separator, punctuation.terminator, punctuation.section, punctuation.accessor",
    ),
    (Role::Wrong, "invalid, markup.deleted"),
    (
        Role::Text,
        "source.shell variable.other.member, string source.shell",
    ),
];

/// A color as `bat` reads it: with an alpha of 0 the first two digits are one
/// of the 256 of the terminal, and with 1 it is the terminal's own.
fn hex(color: Color) -> String {
    match color {
        Color::Default => "#00000001".to_owned(),
        Color::Index(index) => format!("#{index:02x}000000"),
        Color::Rgb(rgb) => rgb.to_string(),
    }
}

fn rule(scope: &str, style: Style) -> String {
    let weight = match (style.bold, style.underline) {
        (true, true) => "bold underline",
        (true, false) => "bold",
        (false, true) => "underline",
        (false, false) => "",
    };
    format!(
        "<dict><key>scope</key><string>{scope}</string><key>settings</key><dict>\
         <key>foreground</key><string>{}</string>\
         <key>fontStyle</key><string>{weight}</string></dict></dict>\n",
        hex(style.fg)
    )
}

/// The theme, in the format of TextMate, which is the one `bat` reads.
pub fn theme(wear: &Wear) -> String {
    let rules: String = SCOPES
        .iter()
        .map(|(role, scope)| rule(scope, wear.role(*role)))
        .collect();
    let gutter = hex(wear.token("faint"));
    let line = hex(wear.token("box"));
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <plist version=\"1.0\"><dict><key>name</key><string>{NAME}</string>\
         <key>settings</key><array>\n\
         <dict><key>settings</key><dict>\
         <key>foreground</key><string>#00000001</string>\
         <key>background</key><string>#00000001</string>\
         <key>gutterForeground</key><string>{gutter}</string>\
         <key>lineHighlight</key><string>{line}</string>\
         </dict></dict>\n{rules}</array></dict></plist>\n"
    )
}

/// What goes around a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Parts {
    pub numbers: bool,
    pub grid: bool,
    pub title: bool,
    pub changes: bool,
}

impl Parts {
    /// The ones of the settings; for what they do not say, those of `yours`,
    /// the text of the settings `bat` has.
    pub fn new(tools: &Tools, yours: &str) -> Self {
        let own = said(yours, "style");
        let own = own.as_deref().unwrap_or("default");
        let has = |names: &[&str], usual: bool| {
            let mut on = false;
            for word in own.split(',').map(str::trim) {
                on = match word {
                    "default" | "auto" => usual,
                    "full" => true,
                    "plain" => false,
                    _ if names.contains(&word.trim_start_matches('+')) => true,
                    _ if names.contains(&word.trim_start_matches('-')) => false,
                    // `+numbers` is over what it has by itself.
                    _ if on || word.starts_with(['+', '-']) => on || usual,
                    _ => on,
                };
            }
            on
        };
        Self {
            numbers: tools.numbers.unwrap_or_else(|| has(&["numbers"], true)),
            grid: tools.grid.unwrap_or_else(|| has(&["grid"], true)),
            title: tools
                .title
                .unwrap_or_else(|| has(&["header", "header-filename"], true)),
            changes: tools.changes.unwrap_or_else(|| has(&["changes"], true)),
        }
    }

    fn style(self) -> String {
        let all = [
            (self.numbers, "numbers"),
            (self.changes, "changes"),
            (self.grid, "grid"),
            (self.title, "header"),
        ];
        let on: Vec<&str> = all.iter().filter(|p| p.0).map(|p| p.1).collect();
        match on.is_empty() {
            true => "plain".to_owned(),
            false => on.join(","),
        }
    }
}

/// `--style="numbers,grid"` of `bat`'s settings; the last one wins.
fn said(yours: &str, name: &str) -> Option<String> {
    let lines = yours.lines().rev().map(str::trim);
    lines
        .filter_map(|l| l.strip_prefix("--")?.strip_prefix(name))
        .find_map(|l| l.strip_prefix(['=', ' ']))
        .map(|l| l.trim().trim_matches(['"', '\'']).to_owned())
}

/// What `bat` is run with, before what is said in the command line, which goes
/// over it. Nothing, when nothing was asked for.
pub fn options(tools: &Tools, yours: &str) -> String {
    let mut out = Vec::new();
    if [tools.numbers, tools.grid, tools.title, tools.changes]
        .iter()
        .any(Option::is_some)
    {
        out.push(format!("--style={}", Parts::new(tools, yours).style()));
    }
    match tools.wrap {
        Wrap::Auto => {}
        Wrap::Yes => out.push("--wrap=character".to_owned()),
        Wrap::No => out.push("--wrap=never".to_owned()),
    }
    match tools.paging {
        Paging::Auto => {}
        Paging::Always => out.push("--paging=always".to_owned()),
        Paging::Never => out.push("--paging=never".to_owned()),
    }
    out.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use nosh_config::{Config, Depth, Mode};

    fn tools(settings: &[(&str, &str)]) -> Tools {
        let set = settings
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Config::default().with(&set).tools
    }

    #[test]
    fn a_theme_for_each_number_of_colors() {
        let of = |depth| theme(&Wear::new(&Config::default(), Mode::Dark, depth));
        assert!(of(Depth::True).contains("<string>#60a5fa</string>"));
        assert!(of(Depth::Ansi256).contains("<string>#4b000000</string>"));
        let few = of(Depth::Ansi16);
        assert!(few.contains("<string>#04000000</string>"));
        assert!(few.contains("<string>#00000001</string>"));
    }

    #[test]
    fn only_what_was_asked_for_is_said() {
        let yours = "--theme=\"ansi\"\n--style=\"numbers,changes,header\"\n";
        assert_eq!(options(&tools(&[]), yours), "");
        assert_eq!(
            options(&tools(&[("bat-grid", "true")]), yours),
            "--style=numbers,changes,grid,header"
        );
        assert_eq!(
            options(&tools(&[("bat-numbers", "false"), ("bat-wrap", "0")]), ""),
            "--style=changes,grid,header --wrap=never"
        );
        let none = ["numbers", "grid", "title", "changes"].map(|n| format!("bat-{n}"));
        let none: Vec<(&str, &str)> = none.iter().map(|n| (n.as_str(), "false")).collect();
        assert_eq!(options(&tools(&none), ""), "--style=plain");
    }

    #[test]
    fn your_own_parts_are_understood() {
        let parts = |yours: &str| {
            let p = Parts::new(&Tools::default(), yours);
            [p.numbers, p.grid, p.title, p.changes]
        };
        assert_eq!(parts(""), [true; 4]);
        assert_eq!(parts("--style=plain"), [false; 4]);
        assert_eq!(
            parts("--style=full\n--style numbers"),
            [true, false, false, false]
        );
        assert_eq!(parts("--style='header,grid'"), [false, true, true, false]);
        assert_eq!(parts("--style=default,-grid"), [true, false, true, true]);
        assert_eq!(parts("--style=-grid"), [true, false, true, true]);
    }
}
