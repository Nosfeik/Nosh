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
use nosh_config::{Color, Config};

/// What nosh knows that `lsd` does not draw by itself.
const ICONS: &[(&str, &[&str])] = &[
    (
        "\u{f0306}",
        &["kdbx", "pfx", "p12", "ppk", "jks", "keystore", "keytab"],
    ),
    ("\u{f0516}", &["ccache", "kirbi"]),
    ("\u{f0582}", &["ovpn"]),
    ("\u{f06f3}", &["pcap", "pcapng", "cap"]),
    ("\u{f0437}", &["nmap", "gnmap", "nse"]),
    ("\u{f0423}", &["hash", "hashes", "ntds", "sam"]),
];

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

pub fn icons() -> String {
    let mut out = "extension:\n".to_owned();
    for (icon, ends) in ICONS {
        for end in *ends {
            out.push_str(&format!("  {end}: \"{icon}\"\n"));
        }
    }
    out
}

/// The drawing beside a name: nosh's, or the one `lsd` has for the files of
/// the samples.
pub(crate) fn icon(name: &str) -> Option<&'static str> {
    let end = name.rsplit_once('.')?.1;
    let own = ICONS.iter().find(|i| i.1.contains(&end)).map(|i| i.0);
    own.or(match end {
        "sh" => Some("\u{f489}"),
        "txt" => Some("\u{f15c}"),
        "md" => Some("\u{e609}"),
        "json" => Some("\u{e60b}"),
        "py" => Some("\u{e606}"),
        "xml" => Some("\u{f121}"),
        "zip" => Some("\u{f410}"),
        "pem" | "key" => Some("\u{f0306}"),
        "apk" => Some("\u{e70e}"),
        _ => None,
    })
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
    fn colors_are_the_ones_of_the_terminal() {
        let of = |depth| colors(&Wear::new(&Config::default(), Mode::Dark, depth));
        assert!(of(Depth::True).starts_with("user: [180, 188, 208]\n"));
        assert!(of(Depth::True).contains("permission:\n  read: [180, 188, 208]\n"));
        assert!(of(Depth::Ansi16).starts_with("user: reset\ngroup: 8\n"));
        assert!(!of(Depth::Ansi256).contains('['));
    }
}
