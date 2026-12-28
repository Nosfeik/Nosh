//! The settings of `lsd` in nosh's palette.
//!
//! `lsd` looks for `config.yaml`, `colors.yaml` and `icons.yaml` in
//! `~/.config/lsd` first and in `$XDG_CONFIG_HOME/lsd` after (1.0 and later;
//! before, only in the second), and `--config-file` moves the first of the
//! three alone. So it is given a home of its own, for that command only, with
//! the three of them in it: yours with nosh's colors, and what the settings
//! of nosh say over it.

use crate::wear::Wear;
use crate::yaml::Yaml;
use nosh_config::section::shape::Charset;
use nosh_config::section::tools::{COLUMNS, Column, Folders, ListDate, ListIcons, ListSize, Order};
use nosh_config::{Color, Config, Icons};

/// Yours, with what nosh's settings say over it.
pub(crate) fn merged(config: &Config, yours: &str) -> Yaml {
    let tools = &config.tools;
    let mut yaml = Yaml::parse(yours);
    yaml.set("color.theme", "custom");
    let icons = match (tools.icons, config.prompt.charset) {
        (ListIcons::Auto, Charset::Ascii) => ListIcons::None,
        (ListIcons::Auto, Charset::Unicode) => ListIcons::Unicode,
        (icons, _) => icons,
    };
    let theme = match icons {
        ListIcons::Auto => None,
        ListIcons::None => {
            yaml.set("icons.when", "never");
            None
        }
        ListIcons::Nerd => Some("fancy"),
        ListIcons::Unicode => Some("unicode"),
    };
    if let Some(theme) = theme {
        yaml.set("icons.theme", theme);
        if yaml.get("icons.when").as_deref() == Some("never") {
            yaml.set("icons.when", "auto");
        }
    }
    if !tools.columns.is_empty() {
        let name = |c: &Column| COLUMNS.iter().find(|n| n.1 == *c).map(|n| n.0);
        let names: Vec<&str> = tools.columns.iter().filter_map(name).collect();
        yaml.set_list("blocks", &names);
    }
    let order = match tools.order {
        Order::Auto => None,
        Order::Name => Some("name"),
        Order::Time => Some("time"),
        Order::Size => Some("size"),
        Order::Extension => Some("extension"),
    };
    let folders = match tools.folders {
        Folders::Auto => None,
        Folders::First => Some("first"),
        Folders::Last => Some("last"),
        Folders::Mixed => Some("none"),
    };
    let date = match tools.date {
        ListDate::Auto => None,
        ListDate::Iso => Some("'+%Y-%m-%d %H:%M'"),
        ListDate::Relative => Some("relative"),
        ListDate::Whole => Some("date"),
    };
    let size = match tools.size {
        ListSize::Auto => None,
        ListSize::Whole => Some("default"),
        ListSize::Short => Some("short"),
        ListSize::Bytes => Some("bytes"),
    };
    let header = tools.header.map(|yes| if yes { "true" } else { "false" });
    for (key, value) in [
        ("sorting.column", order),
        ("sorting.dir-grouping", folders),
        ("date", date),
        ("size", size),
        ("header", header),
    ] {
        if let Some(value) = value {
            yaml.set(key, value);
        }
    }
    yaml
}

/// The whole `config.yaml`: `yours` is the text of the one you have.
pub fn config(config: &Config, yours: &str) -> String {
    merged(config, yours).text()
}

pub fn colors(wear: &Wear) -> String {
    let mut out = String::new();
    let mut open = "";
    for (name, color) in wear.details() {
        let color = match color {
            // The color of the letters.
            Color::Default => "reset".to_owned(),
            Color::Index(index) => index.to_string(),
            Color::Rgb(c) => format!("[{}, {}, {}]", c.r, c.g, c.b),
        };
        match name.split_once('.') {
            Some((table, key)) => {
                if table != open {
                    out.push_str(&format!("{table}:\n"));
                }
                open = table;
                out.push_str(&format!("  {key}: {color}\n"));
            }
            None => out.push_str(&format!("{name}: {color}\n")),
        }
    }
    out
}

/// The whole `icons.yaml`. `lsd` puts it over its own, and only looks at it
/// when the drawings are the ones of a Nerd Font.
pub fn icons(config: &Config) -> String {
    let mut out = String::new();
    for (table, pairs) in Icons::new(&config.tools.drawn).told() {
        out.push_str(&format!("{table}:\n"));
        for (name, icon) in pairs {
            out.push_str(&format!("  {}: {}\n", quoted(name), quoted(icon)));
        }
    }
    out
}

/// A text of YAML that is a text whatever it says: `1`, `yes`, `a: b`.
fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nosh_config::{Depth, Mode};

    fn with(settings: &[(&str, &str)]) -> Config {
        let set = settings
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Config::default().with(&set)
    }

    #[test]
    fn yours_stays_but_for_the_colors() {
        let yours = "size: short\nsymlink-arrow: ⇒\nicons:\n  when: always\n";
        let text = config(&Config::default(), yours);
        assert_eq!(
            text,
            "size: short\nsymlink-arrow: ⇒\nicons:\n  when: always\ncolor:\n  theme: custom\n"
        );
        let set = [
            ("list-size", "bytes"),
            ("list-icons", "none"),
            ("list-columns", "git"),
        ];
        let text = config(&with(&set), yours);
        assert!(text.contains("when: never") && text.contains("size: bytes"));
        assert!(text.contains("  - git\n  - name\n"));
        assert!(text.contains("symlink-arrow: ⇒"));
    }

    #[test]
    fn a_font_without_drawings_gets_none() {
        assert!(config(&with(&[("charset", "ascii")]), "").contains("when: never"));
        assert!(config(&with(&[("charset", "unicode")]), "").contains("theme: unicode"));
    }

    #[test]
    fn names_are_written_so_that_they_are_read() {
        let text = icons(&with(&[
            ("list.icons.Yes", "loot"),
            ("list.icons.a: \"b\"\\", "\""),
            ("list.icons.*.1", "scans"),
        ]));
        for line in [
            "name:\n",
            "  \"dev\": \"\u{f0322}\"\n",
            "  \"música\": \"\u{f1359}\"\n",
            "  \"yes\": \"\u{f0726}\"\n",
            "  \"a: \\\"b\\\"\\\\\": \"\\\"\"\n",
            "extension:\n  \"1\": \"\u{f1276}\"\n",
        ] {
            assert!(text.contains(line), "{line}\n{text}");
        }
        // The ones it already has are not said again.
        assert!(!text.contains("\".git\"") && !text.contains("\"downloads\""));
    }

    #[test]
    fn colors_are_the_ones_of_the_terminal() {
        let of = |depth| colors(&Wear::new(&Config::default(), Mode::Dark, depth));
        assert!(of(Depth::True).starts_with("user: [180, 188, 208]\n"));
        assert!(of(Depth::True).contains("permission:\n  read: [180, 188, 208]\n"));
        assert!(of(Depth::Ansi16).starts_with("user: reset\ngroup: 8\n"));
        assert!(!of(Depth::Ansi256).contains('['));
    }
}
