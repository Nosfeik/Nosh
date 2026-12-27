//! The colors of a palette in the terminal: `palette NAME [light]`. Each role,
//! over its background where it has one, and a listing as a tool that wears it
//! would write it.

use nosh_config::{Color, Config, Depth, Mode, Palette, Style, Theme, Token};

const ROLES: &[&[(&str, Token)]] = &[
    &[
        ("accent", Token::Accent),
        ("theirs", Token::Theirs),
        ("mine", Token::Mine),
        ("error", Token::Error),
        ("change", Token::Change),
    ],
    &[
        ("command", Token::Command),
        ("runner", Token::Runner),
        ("option", Token::Option),
        ("string", Token::String),
        ("path", Token::Path),
        ("var", Token::Var),
    ],
    &[
        ("text", Token::Text),
        ("soft", Token::Soft),
        ("dim", Token::Dim),
        ("faint", Token::Faint),
        ("frame", Token::Frame),
    ],
];

/// Permissions, size, name and its color.
const FILES: &[(&str, &str, &str, Token)] = &[
    ("drwxr-xr-x", "4.0K", "evidencias", Token::Mine),
    ("lrwxrwxrwx", "  17", "wordlists", Token::Option),
    ("-rwxr-xr-x", "8.2K", "poc.py", Token::Command),
    ("-rw-r--r--", " 41K", "full.nmap", Token::Text),
    ("-rw-r--r--", "1.3M", "loot.tar.gz", Token::Var),
    ("-rw-------", " 380", "notas.md", Token::String),
];

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut config = Config::default();
    config.look.palette = args
        .first()
        .filter(|n| *n != "nosh")
        .cloned()
        .unwrap_or_default();
    let mode = match args.get(1).map(String::as_str) {
        Some("light") => Mode::Light,
        _ => Mode::Dark,
    };
    let theme = Theme::new(&config, mode, Depth::True);
    if args.get(1).is_some_and(|a| a == "ground") || args.get(2).is_some_and(|a| a == "ground") {
        let hex = |color: Option<nosh_config::Rgb>| color.map(|c| c.to_string());
        let text = match theme.palette.color(Token::Text) {
            Color::Rgb(rgb) => Some(rgb),
            _ => None,
        };
        let all = [hex(theme.palette.ground), hex(text)];
        println!(
            "{}",
            all.map(Option::unwrap_or_default)
                .join("/")
                .replace('#', "")
        );
        return;
    }
    let paint = |token: Token, text: &str| ink(&theme.palette, token, None, text);
    for row in ROLES {
        let row = row.iter().map(|(name, token)| paint(*token, name));
        println!("{}", row.collect::<Vec<_>>().join("  "));
    }
    let on = |token, on, text: &str| ink(&theme.palette, token, Some(on), text);
    println!(
        "{} {} {}",
        on(Token::Text, Token::Box, " box "),
        on(Token::AccentStrong, Token::AccentDim, " accent-dim "),
        on(Token::TheirsStrong, Token::TheirsDim, " theirs-dim "),
    );
    println!();
    for (mode, size, name, token) in FILES {
        let (mode, size) = (paint(Token::Dim, mode), paint(Token::Soft, size));
        println!("{mode}  {size}  {}", paint(*token, name));
    }
}

fn ink(palette: &Palette, token: Token, on: Option<Token>, text: &str) -> String {
    let style = Style {
        fg: palette.color(token),
        bg: on.map_or(Color::Default, |on| palette.color(on)),
        ..Style::default()
    };
    format!("{}{text}\x1b[0m", style.sgr(Depth::True))
}
