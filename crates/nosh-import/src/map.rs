//! From what a powerlevel10k configuration says to the settings of nosh that
//! come closest. The pieces, the layouts and the options are looked for by
//! name among the ones nosh has when it runs.

use crate::read::{Old, drawn};
use nosh_config::section::piece::PIECES;
use nosh_config::section::shape::LAYOUT;
use nosh_config::section::{Config, Piece, Prompt};
use nosh_config::{Accent, Color, ErrorHue, Mine, Mode, Palette, Rgb, Token, describe};
use nosh_prompt::piece::{Takes, kind};
use std::collections::BTreeMap;

/// Said in Spanish and in English.
pub type Said = [&'static str; 2];

/// What comes out of a configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Import {
    pub config: Config,
    /// Each thing that was there, and what it is here.
    pub kept: Vec<(String, String)>,
    /// What has nothing like it, and why.
    pub lost: Vec<(String, Said)>,
    /// The pieces that are there now and were not.
    pub added: Vec<Piece>,
    /// The ones nosh has that nobody has asked for.
    pub more: Vec<Piece>,
}

/// What a segment is here.
enum Is {
    /// The first of these that there is.
    Piece(&'static [&'static str]),
    /// All of these that there are.
    Pieces(&'static [&'static str]),
    /// Another says it, wherever it is.
    Said(&'static str),
    /// It is drawn always, beside the mark, when no piece says it.
    Mark(&'static [&'static str]),
    Logo,
    Arrow,
    Never(Said),
}

const NOT_YET: Said = ["nosh no tiene esta pieza", "nosh has no such piece"];
const NETWORK: Said = [
    "hay que salir a la red para saberlo",
    "it takes going out to the network",
];
const OWN: Said = [
    "es una función tuya, y nosh no corre nada en cada prompt; con la pieza text puedes enseñar un archivo o una variable",
    "it is a function of yours, and nosh runs nothing at each prompt; the text piece can show a file or a variable",
];

/// Every segment powerlevel10k comes with.
const SEGMENTS: &[(&str, Is)] = &[
    ("dir", Is::Piece(&["dir"])),
    ("vcs", Is::Piece(&["git"])),
    ("status", Is::Piece(&["result"])),
    ("context", Is::Piece(&["machine"])),
    ("command_execution_time", Is::Piece(&["took"])),
    ("time", Is::Piece(&["time"])),
    ("vpn_ip", Is::Piece(&["vpn"])),
    ("nordvpn", Is::Said("vpn")),
    ("os_icon", Is::Logo),
    ("prompt_char", Is::Arrow),
    ("background_jobs", Is::Mark(&["jobs"])),
    ("vi_mode", Is::Piece(&["vi"])),
    ("direnv", Is::Piece(&["direnv"])),
    ("per_directory_history", Is::Piece(&["history"])),
    ("cpu_arch", Is::Piece(&["arch"])),
    ("ranger", Is::Piece(NESTED)),
    ("yazi", Is::Piece(NESTED)),
    ("nnn", Is::Piece(NESTED)),
    ("lf", Is::Piece(NESTED)),
    ("xplr", Is::Piece(NESTED)),
    ("vim_shell", Is::Piece(NESTED)),
    ("midnight_commander", Is::Piece(NESTED)),
    ("nix_shell", Is::Piece(NESTED)),
    ("chezmoi_shell", Is::Piece(NESTED)),
    ("toolbox", Is::Piece(NESTED)),
    ("load", Is::Piece(&["load"])),
    ("ram", Is::Piece(&["ram"])),
    ("swap", Is::Piece(&["swap"])),
    ("disk_usage", Is::Piece(&["disk"])),
    ("battery", Is::Piece(&["battery"])),
    ("ip", Is::Piece(&["ip"])),
    ("wifi", Is::Piece(&["wifi"])),
    ("proxy", Is::Piece(&["proxy"])),
    ("public_ip", Is::Never(NETWORK)),
    ("virtualenv", Is::Piece(&["python"])),
    ("anaconda", Is::Piece(&["python"])),
    ("pyenv", Is::Piece(&["python"])),
    ("node_version", Is::Piece(&["node"])),
    ("nodenv", Is::Piece(&["node"])),
    ("nvm", Is::Piece(&["node"])),
    ("nodeenv", Is::Piece(&["node"])),
    ("go_version", Is::Piece(&["go"])),
    ("goenv", Is::Piece(&["go"])),
    ("rust_version", Is::Piece(&["rust"])),
    ("rbenv", Is::Piece(&["ruby"])),
    ("rvm", Is::Piece(&["ruby"])),
    ("fvm", Is::Piece(&["dart"])),
    ("luaenv", Is::Piece(&["lua"])),
    ("jenv", Is::Piece(&["java"])),
    ("java_version", Is::Piece(&["java"])),
    ("plenv", Is::Piece(&["perl"])),
    ("perlbrew", Is::Piece(&["perl"])),
    ("phpenv", Is::Piece(&["php"])),
    ("php_version", Is::Piece(&["php"])),
    ("laravel_version", Is::Piece(&["php"])),
    ("scalaenv", Is::Piece(&["scala"])),
    ("haskell_stack", Is::Piece(&["haskell"])),
    ("dotnet_version", Is::Piece(&["dotnet"])),
    ("package", Is::Piece(&["package"])),
    // Of any language: each one has its own piece.
    ("asdf", Is::Pieces(LANGUAGES)),
    ("mise", Is::Pieces(LANGUAGES)),
    ("kubecontext", Is::Piece(&["kube"])),
    ("terraform", Is::Piece(&["terraform"])),
    ("terraform_version", Is::Piece(&["terraform"])),
    ("aws", Is::Piece(&["aws"])),
    ("aws_eb_env", Is::Piece(&["beanstalk", "aws"])),
    ("azure", Is::Piece(&["azure"])),
    ("gcloud", Is::Piece(&["gcloud"])),
    ("google_app_cred", Is::Piece(&["googlecred", "gcloud"])),
    ("todo", Is::Piece(&["todo"])),
    ("timewarrior", Is::Piece(&["timew"])),
    ("taskwarrior", Is::Piece(&["task"])),
    // The one Exegol puts: `user@domain`.
    ("exegol_context", Is::Piece(&["identity"])),
];

/// A shell inside of another program.
const NESTED: &[&str] = &["nested"];
/// What a manager of versions of anything is used for.
const LANGUAGES: &[&str] = &[
    "node", "python", "go", "ruby", "java", "rust", "php", "lua", "perl", "dart", "scala",
    "haskell", "dotnet", "elixir", "zig",
];

/// The names of the pieces this table hopes to find.
pub fn hoped() -> impl Iterator<Item = &'static str> {
    SEGMENTS.iter().flat_map(|(_, is)| {
        match is {
            Is::Piece(names) | Is::Mark(names) => &names[..names.len().min(1)],
            Is::Pieces(names) => names,
            _ => &[],
        }
        .iter()
        .copied()
    })
}

fn known(names: &[&str]) -> Option<Piece> {
    names.iter().find_map(|name| Piece::named(name))
}

/// `base`: the settings there are. What is not of the prompt stays.
pub fn map(old: &Old, base: &Config) -> Import {
    let mut work = Work {
        old,
        out: Import {
            config: base.clone(),
            kept: Vec::new(),
            lost: Vec::new(),
            added: Vec::new(),
            more: Vec::new(),
        },
    };
    work.out.config.prompt = Prompt::default();
    let wanted = work.pieces();
    work.shape();
    work.after();
    work.each(&wanted);
    work.colors();
    let now = work.out.config.prompt.wanted();
    let new = |p: &Piece| !wanted.iter().any(|(_, piece)| piece == p);
    work.out.added = now.iter().copied().filter(new).collect();
    let rest = PIECES.iter().map(|p| p.1);
    work.out.more = rest.filter(|p| !now.contains(p)).collect();
    work.out
}

struct Work<'a> {
    old: &'a Old,
    out: Import,
}

impl Work<'_> {
    /// Changes a setting as if it was written in the file. `false` when nosh
    /// does not take it.
    fn set(&mut self, key: &str, value: &str) -> bool {
        match describe::set(&self.out.config, key, value) {
            Ok(new) => {
                self.out.config = new;
                true
            }
            Err(_) => false,
        }
    }

    fn kept(&mut self, was: &str, is: impl Into<String>) {
        self.out.kept.push((was.to_owned(), is.into()));
    }

    fn lost(&mut self, was: impl Into<String>, why: Said) {
        self.out.lost.push((was.into(), why));
    }

    /// The segments of both sides, line by line. The answer: each segment that
    /// is a piece here.
    fn pieces(&mut self) -> Vec<(String, Piece)> {
        let mut all: Vec<(String, Piece)> = Vec::new();
        let sides = [("LEFT", "left", "before"), ("RIGHT", "right", "beside")];
        let several = sides.iter().any(|(of, ..)| self.lines(of).len() > 1);
        let mut lists: BTreeMap<&str, Vec<Piece>> = BTreeMap::new();
        let (mut logo, mut arrow) = (false, false);
        for (of, over, beside) in sides {
            let lines = self.lines(of);
            let last = lines.len().saturating_sub(1);
            for (at, line) in lines.iter().enumerate() {
                // The last line is the one of the command.
                let list = if several && at == last { beside } else { over };
                for segment in line {
                    let found = match self.segment(segment) {
                        Found::Logo => {
                            logo = true;
                            continue;
                        }
                        Found::Arrow => {
                            arrow = true;
                            continue;
                        }
                        Found::Pieces(pieces) => pieces,
                    };
                    for piece in found {
                        if !all.iter().any(|(_, p)| *p == piece) {
                            lists.entry(list).or_default().push(piece);
                        }
                        all.push((segment.clone(), piece));
                    }
                }
            }
        }
        // `result` says the time a command took, if nothing else does.
        let has = |all: &[(String, Piece)], piece| all.iter().any(|(_, p)| *p == piece);
        if has(&all, Piece::Result)
            && self
                .old
                .get("COMMAND_EXECUTION_TIME_PRECISION")
                .is_none_or(|p| p == "0")
        {
            for list in lists.values_mut() {
                list.retain(|p| *p != Piece::Took);
            }
            for (_, piece) in &mut all {
                if *piece == Piece::Took {
                    *piece = Piece::Result;
                }
            }
        }
        // What the work of a pentester needs, where it is easier to find: the
        // address after the folder, and the target at the end.
        if !has(&all, Piece::Vpn) {
            let left = lists.entry("left").or_default();
            let after = left.iter().position(|p| *p == Piece::Dir);
            left.insert(after.map_or(left.len(), |at| at + 1), Piece::Vpn);
        }
        lists.entry("right").or_default().push(Piece::Target);

        let mut names: Vec<Piece> = Vec::new();
        for (key, list) in &lists {
            let text: Vec<&str> = list.iter().map(|p| p.name()).collect();
            self.set(key, &text.join(","));
            names.extend(list);
        }
        let usual = Piece::USUAL.iter().all(|p| names.contains(p));
        if !usual {
            let mut text: Vec<Piece> = PIECES.iter().map(|p| p.1).collect();
            text.retain(|p| names.contains(p));
            let text: Vec<&str> = text.iter().map(|p| p.name()).collect();
            self.set("pieces", &text.join(","));
        }
        let mut told: Vec<(&str, Vec<&str>)> = Vec::new();
        for (segment, piece) in &all {
            match told.last_mut().filter(|last| last.0 == segment) {
                Some(last) => last.1.push(piece.name()),
                None => told.push((segment, vec![piece.name()])),
            }
        }
        for (segment, pieces) in told {
            self.kept(segment, pieces.join(" "));
        }
        self.set("mark", if logo { "logo" } else { "none" });
        if logo {
            self.kept("os_icon", "mark = logo");
        }
        self.shape_of(several, arrow);
        all
    }

    /// The segments of a side, in its lines.
    fn lines(&self, side: &str) -> Vec<Vec<String>> {
        let list = self.old.list(&format!("{side}_PROMPT_ELEMENTS"));
        list.split(|segment| segment == "newline")
            .map(|line| {
                line.iter()
                    .map(|s| s.trim_end_matches("_joined").to_owned())
                    .collect()
            })
            .collect()
    }

    fn segment(&mut self, name: &str) -> Found {
        let is = SEGMENTS.iter().find(|s| s.0 == name).map(|s| &s.1);
        let pieces: Vec<Piece> = match is {
            Some(Is::Logo) => return Found::Logo,
            Some(Is::Arrow) => return Found::Arrow,
            Some(Is::Piece(names) | Is::Mark(names)) => known(names).into_iter().collect(),
            Some(Is::Pieces(names)) => names.iter().filter_map(|n| Piece::named(n)).collect(),
            Some(Is::Said(_) | Is::Never(_)) => Vec::new(),
            // One of theirs, or of nosh by its own name.
            None => {
                let named = Piece::named(name).filter(|_| !self.old.own.contains(name));
                named.into_iter().collect()
            }
        };
        if pieces.is_empty() {
            match is {
                Some(Is::Said(other)) => self.kept(name, *other),
                Some(Is::Mark(_)) => self.kept(name, "mark"),
                Some(Is::Never(why)) => self.lost(name, *why),
                Some(_) => self.lost(name, NOT_YET),
                None => self.lost(name, OWN),
            }
        }
        Found::Pieces(pieces)
    }

    // -------------------------------------------------------------- the look

    fn shape_of(&mut self, several: bool, arrow: bool) {
        self.set("rows", if several { "above" } else { "one" });
        self.set("sign", if arrow { "arrow" } else { "none" });
    }

    /// The layout that needs the fewest changes to be as the old one, and
    /// those changes.
    fn shape(&mut self) {
        let old = self.old;
        let drawn = |name: &str| old.drawn(name).unwrap_or_default();
        let get = |config: &Config, key: &str| describe::get(config, key).unwrap_or_default();
        let rows = get(&self.out.config, "rows");
        let several = rows != "one";
        let mut want = vec![("rows", rows), ("sign", get(&self.out.config, "sign"))];
        let mut add = |key, value: &str| want.push((key, value.to_owned()));

        // One background for all, one for each, or none.
        let fill = match old.get("BACKGROUND") {
            Some("") => "none",
            Some(_) => "soft",
            None if old.of("dir", "BACKGROUND").is_some_and(|b| !b.is_empty()) => "solid",
            None => "none",
        };
        add("fill", fill);
        let between = if fill == "none" {
            drawn("LEFT_SUBSEGMENT_SEPARATOR")
        } else {
            drawn("LEFT_SEGMENT_SEPARATOR")
        };
        add(
            "joint",
            joint(&between).unwrap_or(if fill == "none" { "space" } else { "flat" }),
        );
        if fill != "none" {
            add("ends", ends(&drawn("LEFT_PROMPT_LAST_SEGMENT_END_SYMBOL")));
        }
        if several {
            let side = |name: &str| !drawn(name).trim().is_empty();
            let frame = match (
                side("MULTILINE_FIRST_PROMPT_PREFIX"),
                side("MULTILINE_FIRST_PROMPT_SUFFIX"),
            ) {
                (true, true) => "both",
                (true, false) => "left",
                (false, true) => "right",
                (false, false) => "none",
            };
            add("frame", frame);
            let gap = match drawn("MULTILINE_FIRST_PROMPT_GAP_CHAR").trim() {
                "" => "blank",
                "─" | "━" | "-" | "—" => "line",
                _ => "dots",
            };
            add("gap", gap);
        }
        let none = old.get("VISUAL_IDENTIFIER_EXPANSION") == Some("");
        let few = old.get("VCS_BRANCH_ICON") == Some("") && old.get("OS_ICON_FOREGROUND").is_none();
        add(
            "icons",
            match (none, few) {
                (true, _) => "none",
                (_, true) => "few",
                _ => "many",
            },
        );
        let words = ["DIR", "VCS", "TIME", "CONTEXT", "COMMAND_EXECUTION_TIME"];
        let says = |name: &&str| {
            drawn(&format!("{name}_PREFIX"))
                .chars()
                .any(char::is_alphabetic)
        };
        add(
            "words",
            if words.iter().any(says) {
                "many"
            } else {
                "few"
            },
        );

        let of = |layout: &str| describe::set(&Config::default(), "layout", layout).ok();
        let differs = |config: &Config| {
            let differs = want
                .iter()
                .filter(|(key, value)| get(config, key) != *value);
            differs
                .map(|(key, value)| (*key, value.clone()))
                .collect::<Vec<_>>()
        };
        let best = LAYOUT
            .iter()
            .filter_map(|(name, _)| Some((*name, differs(&of(name)?))))
            .min_by_key(|(_, changes)| changes.len());
        let Some((layout, changes)) = best else {
            return;
        };
        self.out.config.prompt.reshape = nosh_config::section::shape::Reshape::default();
        self.set("layout", layout);
        for (key, value) in &changes {
            self.set(key, value);
        }
        let changes = changes
            .iter()
            .map(|(key, value)| format!("{key} = {value}"));
        let all: Vec<String> = std::iter::once(layout.to_owned()).chain(changes).collect();
        // As its own wizard calls them.
        let family = match fill {
            "soft" => "classic",
            "solid" => "rainbow",
            _ => "lean",
        };
        self.kept(family, all.join(" · "));

        // `❯` is the only sign there is.
        let sign = drawn("PROMPT_CHAR_OK_VIINS_CONTENT_EXPANSION");
        if !matches!(sign.trim(), "" | "❯") {
            self.lost(
                format!("prompt_char {}", sign.trim()),
                ["el signo de nosh es ❯", "the sign of nosh is ❯"],
            );
        }
    }

    /// What is left of a prompt after Enter, and the air before it.
    fn after(&mut self) {
        let keep = match self.old.get("TRANSIENT_PROMPT") {
            Some("always") => "none",
            Some("same-dir") => "moved",
            _ => "all",
        };
        self.set("keep", keep);
        self.kept("TRANSIENT_PROMPT", format!("keep = {keep}"));
        let spacing = self.old.get("PROMPT_ADD_NEWLINE") == Some("true");
        self.set("spacing", if spacing { "true" } else { "false" });
        self.kept("PROMPT_ADD_NEWLINE", format!("spacing = {spacing}"));
        let charset = match self.old.get("MODE") {
            Some("ascii") => "ascii",
            Some("compatible" | "powerline" | "flat") => "unicode",
            _ => "auto",
        };
        self.set("charset", charset);
        if charset != "auto" {
            self.kept("MODE", format!("charset = {charset}"));
        }
    }

    // ------------------------------------------------------- piece by piece

    /// What is said of each piece: its icon, its word, its commands, and its
    /// options.
    fn each(&mut self, wanted: &[(String, Piece)]) {
        for (segment, piece) in wanted {
            let of = |name: &str| self.old.get(&format!("{}_{name}", segment.to_uppercase()));
            let name = piece.name();
            // Not the ones that are worked out.
            let icon = of("VISUAL_IDENTIFIER_EXPANSION")
                .map(drawn)
                .filter(|i| !i.contains('$'));
            let commands = of("SHOW_ON_COMMAND").map(|text| {
                let words = text.split(['|', ' ']).filter(|w| !w.is_empty());
                words.map(str::to_owned).collect::<Vec<_>>()
            });
            if let Some(icon) = icon
                && self.set(&format!("piece.{name}.icon"), icon.trim())
            {
                self.kept(
                    &format!("{segment} VISUAL_IDENTIFIER_EXPANSION"),
                    format!("piece.{name}.icon"),
                );
            }
            if let Some(commands) = commands.filter(|c| kind(*piece).with != c.as_slice())
                && self.set(&format!("piece.{name}.with"), &commands.join(","))
            {
                self.kept(
                    &format!("{segment} SHOW_ON_COMMAND"),
                    format!("piece.{name}.with"),
                );
            }
        }
        let has = |piece| wanted.iter().any(|(_, p)| *p == piece);
        if let Some(text) = self.old.get("TIME_FORMAT").filter(|_| has(Piece::Time)) {
            let half = ["%I", "%l", "%p", "%r", "%*", "%@", "%t"]
                .iter()
                .any(|p| text.contains(p));
            let seconds = ["%S", "%s", "%T", "%r", "%*"]
                .iter()
                .any(|p| text.contains(p));
            let mut now = Vec::new();
            if half && self.set("piece.time.hours", "12") {
                now.push("hours = 12");
            }
            if seconds && self.set("piece.time.seconds", "true") {
                now.push("seconds = true");
            }
            let now = if now.is_empty() {
                "24 h".to_owned()
            } else {
                now.join(" · ")
            };
            self.kept("TIME_FORMAT", format!("time {now}"));
        }
        // Without saying it, powerlevel10k does it from three seconds on.
        if has(Piece::Took) || wanted.iter().any(|(s, _)| s == "command_execution_time") {
            let from = self
                .old
                .get("COMMAND_EXECUTION_TIME_THRESHOLD")
                .unwrap_or("3");
            if self.set("slow", from) {
                self.kept("COMMAND_EXECUTION_TIME_THRESHOLD", format!("slow = {from}"));
            }
        }
        if has(Piece::Took) {
            let decimals = self
                .old
                .get("COMMAND_EXECUTION_TIME_PRECISION")
                .unwrap_or("0");
            self.option(Piece::Took, &["decimals"], decimals);
        }
        self.folder();
    }

    /// How the path is made shorter.
    fn folder(&mut self) {
        const HOW: Said = [
            "nosh recorta cada carpeta a lo mínimo que la distingue",
            "nosh cuts each folder to the least that tells it apart",
        ];
        let length = self.old.get("SHORTEN_DIR_LENGTH");
        let how = match self.old.get("SHORTEN_STRATEGY") {
            // Only when it is too long, unless any length is too much.
            Some("truncate_to_unique") => match self.old.get("DIR_MAX_LENGTH") {
                Some("0" | "1") => ("unique", None),
                _ => return,
            },
            Some("truncate_to_last") => ("last", Some("1")),
            Some("truncate_middle") => ("middle", None),
            None | Some("") if length.is_none() => return,
            None | Some("") => ("last", length),
            Some(_) => ("", None),
        };
        let (how, length) = how;
        // The option is of the piece: whichever takes a value like this one.
        let taken = !how.is_empty()
            && kind(Piece::Dir).options.iter().any(|option| {
                matches!(option.takes, Takes::Names(names) if names.contains(&how))
                    && self.option(Piece::Dir, &[option.name], how)
            });
        if taken {
            if let Some(length) = length {
                self.option(Piece::Dir, &["folders"], length);
            }
            self.kept("SHORTEN_STRATEGY", format!("dir {how}"));
        } else {
            self.lost("SHORTEN_STRATEGY", HOW);
        }
    }

    /// An option of a piece, by the first of these names that it has.
    fn option(&mut self, piece: Piece, names: &[&str], value: &str) -> bool {
        let has = |name: &&&str| {
            let all = kind(piece).options;
            all.iter()
                .any(|o| o.name == **name && o.accepts(value) && o.usual != value)
        };
        match names.iter().find(has) {
            Some(name) => self.set(&format!("piece.{}.{name}", piece.name()), value),
            None => false,
        }
    }

    // ------------------------------------------------------------ the colors

    /// The colors that mean the same here: of the logo, the sign, the folder,
    /// what went wrong and what has changed. The rest are the palette's.
    fn colors(&mut self) {
        let old = self.old;
        // Over a background of its own, that is the color one sees.
        let solid = describe::get(&self.out.config, "fill").as_deref() == Some("solid");
        let has = |segment: &str| {
            let of = |side: &str| old.list(&format!("{side}_PROMPT_ELEMENTS"));
            of("LEFT").iter().chain(of("RIGHT")).any(|s| s == segment)
        };
        let folder = old
            .of("dir", "BACKGROUND")
            .filter(|b| solid && !b.is_empty())
            .or_else(|| old.of("dir", "FOREGROUND"))
            .and_then(color);
        let sign = |name: &str| old.get(name).filter(|_| has("prompt_char")).and_then(color);
        let mut own: Vec<(&str, Color)> = Vec::new();

        // The logo has the accent.
        let logo = old.get("OS_ICON_FOREGROUND").filter(|_| has("os_icon"));
        if let Some(color) = logo.and_then(color) {
            let name = match color {
                Color::Rgb(rgb) => hue(rgb),
                Color::Index(index) => Some(named(index)),
                Color::Default => None,
            };
            match name {
                Some(name) => {
                    self.set("accent", name);
                    self.kept("OS_ICON", format!("accent = {name}"));
                }
                None => own.push(("accent", color)),
            }
        }
        // `❯` and what is mine have the same one. The folder can have another.
        let mine = sign("PROMPT_CHAR_OK_VIINS_FOREGROUND");
        if let Some(color) = mine.or(folder) {
            own.push(("mine", color));
        }
        if let (Some(folder), Some(mine)) = (folder, mine)
            && folder != mine
        {
            let text = match folder {
                Color::Index(index) => index.to_string(),
                Color::Rgb(rgb) => rgb.to_string(),
                Color::Default => String::new(),
            };
            if self.set("piece.dir.color", &text) {
                self.kept("DIR", format!("piece.dir.color = {text}"));
            }
        }
        let failed = sign("PROMPT_CHAR_ERROR_VIINS_FOREGROUND")
            .or_else(|| old.get("STATUS_ERROR_FOREGROUND").and_then(color));
        // One can only tell what is wrong in a color that is not a gray.
        if let Some(Color::Rgb(rgb)) = failed {
            if rgb.oklch().c > 0.1 {
                own.push(("error", Color::Rgb(rgb)));
            } else {
                self.lost(
                    format!("PROMPT_CHAR_ERROR {rgb}"),
                    [
                        "es casi gris; lo que falla va en el color de error de la paleta",
                        "it is nearly gray; what fails has the error color of the palette",
                    ],
                );
            }
        }
        if let Some(color @ Color::Rgb(_)) = old.get("VCS_MODIFIED_FOREGROUND").and_then(color) {
            own.push(("change", color));
        }
        self.palette(&own);
    }

    /// A palette with what is not already the color of its role.
    fn palette(&mut self, own: &[(&str, Color)]) {
        const NAME: &str = "p10k";
        let mut set = Vec::new();
        // A usual background of each theme.
        for (theme, mode, background) in [
            ("dark", Mode::Dark, 0x16_181d),
            ("light", Mode::Light, 0xff_ffff),
        ] {
            let now = Palette::with(mode, &self.out.config.look);
            for (role, color) in own {
                let token = Token::parse(role).unwrap_or(Token::Accent);
                let rgb = match color {
                    Color::Rgb(rgb) => *rgb,
                    // The blue of the terminal is what is mine already.
                    Color::Index(4 | 12) if *role == "mine" => continue,
                    Color::Index(index) => match of_hue(named(*index), mode) {
                        Some(rgb) => rgb,
                        None => continue,
                    },
                    Color::Default => continue,
                };
                let same = now.color(token) == Color::Rgb(rgb);
                // One that cannot be read over that background is not for it.
                if !same && rgb.contrast(Rgb::from(background)) >= 3.0 {
                    set.push((theme, *role, rgb));
                }
            }
        }
        for (theme, role, rgb) in &set {
            let key = format!("palettes.{NAME}.{theme}.{role}");
            self.set(&key, &rgb.to_string());
        }
        if !set.is_empty() {
            self.set("palette", NAME);
            let mut roles: Vec<&str> = set.iter().map(|s| s.1).collect();
            roles.sort_unstable();
            roles.dedup();
            let roles = roles.join(" ");
            self.kept("FOREGROUND", format!("palette = {NAME} ({roles})"));
        }
    }
}

enum Found {
    Pieces(Vec<Piece>),
    Logo,
    Arrow,
}

/// The joint a separator is.
fn joint(text: &str) -> Option<&'static str> {
    Some(match text.trim().chars().next()? {
        '\u{e0b0}'..='\u{e0b3}' | '>' | '›' | '❯' => "point",
        '\u{e0b4}'..='\u{e0b7}' => "round",
        '\u{e0b8}'..='\u{e0bf}' | '╱' => "slant",
        '|' | '│' | '\u{2503}' => "bar",
        '·' | '•' | '∙' => "dot",
        '/' => "slash",
        _ => return None,
    })
}

fn ends(text: &str) -> &'static str {
    match text.trim().chars().next() {
        Some('░' | '▒' | '▓') => "fade",
        _ => match joint(text) {
            Some(shape @ ("point" | "round" | "slant")) => shape,
            _ => "flat",
        },
    }
}

/// A color as powerlevel10k takes it: a number, `#rrggbb` or its name. The
/// first sixteen are the terminal's, and nobody knows here which ones.
fn color(text: &str) -> Option<Color> {
    const NAMES: [&str; 8] = [
        "black", "red", "green", "yellow", "blue", "magenta", "cyan", "white",
    ];
    let text = text.trim();
    if let Some(rgb) = Rgb::parse(text) {
        return Some(Color::Rgb(rgb));
    }
    if let Some(index) = NAMES.iter().position(|n| *n == text) {
        return u8::try_from(index).ok().map(Color::Index);
    }
    let index: u8 = text.parse().ok()?;
    let level = |step: u8| if step == 0 { 0 } else { 55 + step * 40 };
    Some(match index {
        0..16 => Color::Index(index),
        16..232 => {
            let cube = index - 16;
            Color::Rgb(Rgb {
                r: level(cube / 36),
                g: level(cube / 6 % 6),
                b: level(cube % 6),
            })
        }
        232.. => {
            let gray = 8 + (index - 232) * 10;
            Color::Rgb(Rgb {
                r: gray,
                g: gray,
                b: gray,
            })
        }
    })
}

/// An accent of nosh's own, in a theme.
fn of_hue(name: &str, mode: Mode) -> Option<Rgb> {
    let palette = Palette::new(mode, Accent::parse(name)?, Mine::Auto, ErrorHue::Auto);
    match palette.color(Token::Accent) {
        Color::Rgb(rgb) => Some(rgb),
        _ => None,
    }
}

/// The accent of nosh's own that is this very color.
fn hue(rgb: Rgb) -> Option<&'static str> {
    let setting = describe::SETTINGS.iter().find(|s| s.key == "accent")?;
    let names = setting.choices.iter().map(|c| c.value);
    let is = |name: &str| {
        let modes = [Mode::Dark, Mode::Light];
        modes.iter().any(|mode| of_hue(name, *mode) == Some(rgb))
    };
    names
        .filter(|name| !matches!(*name, "nosbar" | "wallpaper"))
        .find(|name| is(name))
}

/// One of the terminal's sixteen, by the name of its hue.
fn named(index: u8) -> &'static str {
    match index {
        1 | 9 => "red",
        2 | 10 => "green",
        3 | 11 => "yellow",
        4 | 12 => "blue",
        5 | 13 => "purple",
        6 | 14 => "teal",
        _ => "mono",
    }
}
