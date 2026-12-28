//! What each part of a listing and of a file looks like.

use nosh_config::section::tools::Paint;
use nosh_config::{Color, Config, Depth, Mode, Palette, Style, Theme};
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::Path;

/// The columns of a long listing, by the name each part has in `lsd`'s
/// `colors.yaml`, with `list-colors = "vivid"` and with `"soft"`.
///
/// What is old or empty fades; what can be written has the hue of a variable,
/// and what can be run that of a path that is there.
const DETAILS: &[(Detail, &str, &str, &str)] = &[
    (Detail::User, "user", "soft", "dim"),
    (Detail::Group, "group", "short", "faint"),
    (Detail::Read, "permission.read", "soft", "dim"),
    (Detail::Write, "permission.write", "var", "dim"),
    (Detail::Exec, "permission.exec", "path", "dim"),
    (Detail::Sticky, "permission.exec-sticky", "error", "error"),
    (Detail::NoAccess, "permission.no-access", "faint", "faint"),
    (Detail::Octal, "permission.octal", "option", "dim"),
    (Detail::Acl, "permission.acl", "option", "dim"),
    (Detail::Context, "permission.context", "dim", "dim"),
    (Detail::Hour, "date.hour-old", "text", "text"),
    (Detail::Day, "date.day-old", "soft", "soft"),
    (Detail::Older, "date.older", "faint", "faint"),
    (Detail::Nothing, "size.none", "faint", "faint"),
    (Detail::Small, "size.small", "dim", "dim"),
    (Detail::Medium, "size.medium", "string", "soft"),
    (Detail::Large, "size.large", "var", "text"),
    (Detail::Inode, "inode.valid", "dim", "dim"),
    (Detail::NoInode, "inode.invalid", "faint", "faint"),
    (Detail::Links, "links.valid", "soft", "dim"),
    (Detail::NoLinks, "links.invalid", "faint", "faint"),
    (Detail::Edge, "tree-edge", "faint", "faint"),
    (Detail::GitNone, "git-status.default", "faint", "faint"),
    (Detail::GitSame, "git-status.unmodified", "faint", "faint"),
    (Detail::GitIgnored, "git-status.ignored", "faint", "faint"),
    (Detail::GitAdded, "git-status.new-in-index", "path", "path"),
    (Detail::GitNew, "git-status.new-in-workdir", "path", "path"),
    (Detail::GitType, "git-status.typechange", "var", "var"),
    (Detail::GitDeleted, "git-status.deleted", "error", "error"),
    (Detail::GitRenamed, "git-status.renamed", "option", "option"),
    (
        Detail::GitModified,
        "git-status.modified",
        "change",
        "change",
    ),
    (
        Detail::GitConflict,
        "git-status.conflicted",
        "error",
        "error",
    ),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Detail {
    User,
    Group,
    Read,
    Write,
    Exec,
    Sticky,
    NoAccess,
    Octal,
    Acl,
    Context,
    Hour,
    Day,
    Older,
    Nothing,
    Small,
    Medium,
    Large,
    Inode,
    NoInode,
    Links,
    NoLinks,
    Edge,
    GitNone,
    GitSame,
    GitIgnored,
    GitAdded,
    GitNew,
    GitType,
    GitDeleted,
    GitRenamed,
    GitModified,
    GitConflict,
}

/// What a name belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    File,
    Dir,
    /// Anybody can write in it.
    Open,
    Link,
    Broken,
    Exec,
    /// It runs as its owner.
    Suid,
    Pipe,
    Socket,
    Device,
}

impl What {
    /// What there is with a name.
    pub fn of(path: &Path) -> Self {
        let Ok(meta) = path.symlink_metadata() else {
            return Self::Broken;
        };
        let (kind, mode) = (meta.file_type(), meta.mode());
        if kind.is_symlink() {
            return if path.exists() {
                Self::Link
            } else {
                Self::Broken
            };
        }
        if kind.is_dir() {
            return if mode & 0o002 != 0 {
                Self::Open
            } else {
                Self::Dir
            };
        }
        if kind.is_fifo() {
            Self::Pipe
        } else if kind.is_socket() {
            Self::Socket
        } else if !kind.is_file() {
            Self::Device
        } else if mode & 0o6000 != 0 {
            Self::Suid
        } else if mode & 0o111 != 0 {
            Self::Exec
        } else {
            Self::File
        }
    }
}

/// Each kind of file, by its names in `LS_COLORS`.
const NAMES: &[(What, &[&str], &str)] = &[
    (What::File, &["fi", "mh"], ""),
    (What::Dir, &["di", "st"], "mine bold"),
    (What::Open, &["ow", "tw"], "mine bold underline"),
    (What::Link, &["ln"], "option"),
    (What::Broken, &["or", "mi"], "error"),
    (What::Exec, &["ex"], "path bold"),
    (What::Suid, &["su", "sg"], "error bold underline"),
    (What::Pipe, &["pi", "do"], "var"),
    (What::Socket, &["so"], "var"),
    (What::Device, &["bd", "cd"], "var bold"),
];

/// Files by what they end in. What opens a door is theirs, as a user or a
/// host is in the command line.
const ENDS: &[(&str, &[&str])] = &[
    (
        "theirs bold",
        &[
            "kdbx", "pem", "key", "ppk", "pfx", "p12", "jks", "keystore", "keytab", "ccache",
            "kirbi", "ovpn", "gpg", "asc", "htpasswd", "env",
        ],
    ),
    (
        "option",
        &["pcap", "pcapng", "cap", "gnmap", "nmap", "har", "burp"],
    ),
    (
        "runner",
        &[
            "apk", "aab", "ipa", "dex", "jar", "war", "exe", "dll", "msi", "so", "deb", "rpm",
            "iso", "img", "ova", "vmdk", "qcow2",
        ],
    ),
    (
        "var",
        &[
            "zip", "tar", "gz", "tgz", "bz2", "xz", "zst", "7z", "rar", "lz4", "cab",
        ],
    ),
    (
        "string",
        &[
            "png", "jpg", "jpeg", "gif", "webp", "svg", "bmp", "ico", "mp4", "mkv", "webm", "mov",
            "mp3", "flac", "ogg", "wav", "pdf",
        ],
    ),
    ("faint", &["swp", "tmp", "pyc", "o", "part", "lock"]),
];

/// The parts of a file, by the kind each one is in the command line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Text,
    Comment,
    Keyword,
    Command,
    String,
    Escape,
    Number,
    Variable,
    /// `-x`, the key of a JSON, an attribute.
    Key,
    Type,
    Sign,
    /// Brackets, commas and colons.
    Mark,
    Wrong,
}

const ROLES: &[(Role, &str)] = &[
    (Role::Text, ""),
    (Role::Comment, "comment"),
    (Role::Keyword, "reserved"),
    (Role::Command, "command"),
    (Role::String, "string"),
    (Role::Escape, "escape"),
    (Role::Number, "number"),
    (Role::Variable, "var"),
    (Role::Key, "option"),
    (Role::Type, "path"),
    (Role::Sign, "separator"),
    (Role::Mark, "url.sign"),
    (Role::Wrong, "command.unknown"),
];

/// The styles of everything a tool shows, for a shell and its terminal.
#[derive(Debug, Clone)]
pub struct Wear {
    theme: Theme,
    /// As the command line does: with sixteen colors, the terminal's own.
    palette: Palette,
    paint: Paint,
}

impl Wear {
    /// `system` is the theme of the terminal and `depth` its colors, as in
    /// [`Theme::new`].
    pub fn new(config: &Config, system: Mode, depth: Depth) -> Self {
        Self::of(config, &Theme::new(config, system, depth))
    }

    pub fn of(config: &Config, theme: &Theme) -> Self {
        let look = &config.look;
        let few = matches!(theme.depth, Depth::Ansi8 | Depth::Ansi16);
        let palette = if few {
            Palette::new(Mode::Ansi, look.accent, look.mine, look.error)
        } else {
            theme.palette.clone()
        };
        Self {
            theme: theme.clone(),
            palette,
            paint: config.tools.paint,
        }
    }

    pub fn depth(&self) -> Depth {
        self.theme.depth
    }

    /// Colors as this terminal can show them: what is written in a file is
    /// not worked out again by who reads it.
    fn style(&self, text: &str) -> Style {
        self.shown(Style::parse(text, &self.palette).unwrap_or_default())
    }

    fn shown(&self, mut style: Style) -> Style {
        style.fg = style.fg.at(self.theme.depth);
        style.bg = style.bg.at(self.theme.depth);
        style
    }

    /// A name of the palette (`dim`, `box`).
    pub fn token(&self, name: &str) -> Color {
        self.style(name).fg
    }

    pub fn detail(&self, detail: Detail) -> Style {
        let row = DETAILS.iter().find(|d| d.0 == detail);
        row.map_or_else(Style::default, |d| self.style(self.painted(d)))
    }

    fn painted(&self, row: &(Detail, &str, &'static str, &'static str)) -> &'static str {
        match self.paint {
            Paint::Vivid => row.2,
            Paint::Soft => row.3,
        }
    }

    /// Every part of a listing with its name for `lsd`.
    pub(crate) fn details(&self) -> impl Iterator<Item = (&'static str, Color)> + '_ {
        DETAILS
            .iter()
            .map(|d| (d.1, self.style(self.painted(d)).fg))
    }

    /// A file by its kind and, if it is an ordinary one, by its name, in
    /// capitals or not: `lsd` sees no difference.
    pub fn name(&self, what: What, name: &str) -> Style {
        if what == What::File
            && let Some((_, end)) = name.rsplit_once('.')
            && let Some((style, _)) = ENDS
                .iter()
                .find(|e| e.1.iter().any(|own| own.eq_ignore_ascii_case(end)))
        {
            return self.style(style);
        }
        let row = NAMES.iter().find(|n| n.0 == what);
        row.map_or_else(Style::default, |n| self.style(n.2))
    }

    pub fn role(&self, role: Role) -> Style {
        match ROLES.iter().find(|r| r.0 == role) {
            Some((_, kind)) if !kind.is_empty() => {
                let mut style = self.shown(self.theme.style(kind));
                // `bat` has no backgrounds of its own for a word.
                style.bg = Color::Default;
                style.standout = false;
                style
            }
            _ => Style::default(),
        }
    }

    /// For `ls`, `tree`, `fd`, the menus of zsh, and the names in `lsd`.
    pub fn ls_colors(&self) -> String {
        let codes = |style: Style| {
            let sgr = style.sgr(self.theme.depth);
            let codes = sgr.trim_start_matches("\x1b[0").trim_end_matches('m');
            match codes.trim_start_matches(';') {
                "" => "0".to_owned(),
                codes => codes.to_owned(),
            }
        };
        let mut all = vec!["rs=0".to_owned()];
        for (_, keys, style) in NAMES {
            let codes = codes(self.style(style));
            all.extend(keys.iter().map(|key| format!("{key}={codes}")));
        }
        for (style, ends) in ENDS {
            let codes = codes(self.style(style));
            all.extend(ends.iter().map(|end| format!("*.{end}={codes}")));
        }
        all.join(":")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    fn wear(settings: &[(&str, &str)], depth: Depth) -> Wear {
        let set: BTreeMap<String, String> = settings
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Wear::new(&Config::default().with(&set), Mode::Dark, depth)
    }

    #[test]
    fn every_part_has_a_style() {
        let wear = wear(&[], Depth::True);
        for row in DETAILS {
            assert!(Style::valid(row.2) && Style::valid(row.3), "{}", row.1);
        }
        for (.., style) in NAMES {
            assert!(Style::valid(style));
        }
        for (style, ends) in ENDS {
            assert!(Style::valid(style));
            assert!(ends.iter().all(|e| *e == e.to_lowercase()));
        }
        for (role, kind) in ROLES {
            let known = kind.is_empty() || nosh_config::KINDS.iter().any(|k| k.name == *kind);
            assert!(known, "{kind}");
            assert_eq!(wear.role(*role).bg, Color::Default);
        }
    }

    #[test]
    fn ls_colors_says_what_each_terminal_can_show() {
        let says = |settings: &[(&str, &str)], depth| {
            let text = wear(settings, depth).ls_colors();
            let find = |key: &str| {
                let found = text.split(':').find_map(|e| e.strip_prefix(key));
                found.unwrap_or_default().to_owned()
            };
            [find("di="), find("fi="), find("*.zip="), find("*.pem=")]
        };
        assert_eq!(says(&[], Depth::True)[0], "1;38;2;96;165;250");
        assert_eq!(says(&[], Depth::True)[1], "0");
        assert_eq!(says(&[], Depth::Ansi256)[0], "1;38;5;75");
        assert_eq!(says(&[], Depth::Ansi16), ["1;34", "0", "33", "1;35"]);
        assert_eq!(says(&[], Depth::None)[0], "1");
        // The one that is theirs goes with the accent.
        assert_eq!(
            says(&[("accent", "green")], Depth::True)[3],
            "1;38;2;111;217;143"
        );
    }

    #[test]
    fn what_there_is_on_disk() {
        assert_eq!(What::of(Path::new("/tmp")), What::Open);
        assert_eq!(What::of(Path::new("/dev/null")), What::Device);
        assert_eq!(What::of(Path::new("/proc/self/cwd")), What::Link);
        assert_eq!(What::of(Path::new("/bin/sh/no")), What::Broken);
    }

    #[test]
    fn a_name_has_its_kind_first() {
        let wear = wear(&[], Depth::True);
        assert_eq!(wear.name(What::File, "notas.txt"), Style::default());
        assert_ne!(wear.name(What::File, "id.pem"), Style::default());
        assert_eq!(
            wear.name(What::Exec, "id.pem"),
            wear.name(What::Exec, "x"),
            "as `ls` does"
        );
    }

    #[test]
    fn a_file_has_the_colors_of_the_line() {
        let own = wear(&[("styles.string", "2")], Depth::True);
        assert_eq!(own.role(Role::String).fg, Color::Index(2));
        let soft = wear(&[("commands", "soft")], Depth::True);
        assert_ne!(
            soft.role(Role::Command),
            wear(&[], Depth::True).role(Role::Command)
        );
    }
}
