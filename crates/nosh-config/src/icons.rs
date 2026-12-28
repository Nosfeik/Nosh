//! The drawings beside the names of a listing: what `lsd` has none for, or one
//! that says something else, and the ones you choose in `[list.icons]`.
//!
//! `lsd` looks at the whole name first, in lowercase, and then at what is
//! after its last dot. It does the same for folders and for files, so no
//! drawing here has the shape of a folder unless `lsd` has it so.

use crate::section::Typed;
use std::collections::BTreeMap;
use std::path::Path;
use unicode_width::UnicodeWidthChar;

/// A drawing and the names that have it.
struct Icon {
    drawing: &'static str,
    /// The ones nosh gives it to.
    ours: &'static [&'static str],
    /// The ones `lsd` draws like this without anybody telling it.
    theirs: &'static [&'static str],
}

const fn icon(
    drawing: &'static str,
    ours: &'static [&'static str],
    theirs: &'static [&'static str],
) -> Icon {
    Icon {
        drawing,
        ours,
        theirs,
    }
}

const NAMES: &[Icon] = &[
    // Who writes programs.
    icon(
        "\u{f0322}",
        &["dev", "develop", "development", "desarrollo"],
        &[],
    ),
    icon("\u{f0174}", &["code", "codigo", "código"], &[]),
    icon("\u{f19fc}", &[], &["src", "source"]),
    icon(
        "\u{f14de}",
        &["project", "projects", "proyecto", "proyectos"],
        &[],
    ),
    icon(
        "\u{f0ccf}",
        &["repo", "repos", "repositories", "repositorios"],
        &[],
    ),
    icon("\u{f02a2}", &["git"], &[]),
    icon("\u{e5fb}", &[], &[".git"]),
    icon("\u{e5fd}", &[], &[".github"]),
    icon("\u{f08ea}", &["build", "builds"], &[]),
    icon("\u{f487}", &[], &["dist"]),
    icon("\u{eae8}", &["bin", "sbin"], &[]),
    icon("\u{f0431}", &["lib", "lib32", "lib64", "libs"], &[]),
    icon("\u{f0fd}", &["include", "includes"], &[]),
    icon(
        "\u{f02d}",
        &["docs", "documentos", "documentacion", "documentación"],
        &["doc", "documents"],
    ),
    icon("\u{f0668}", &["pruebas"], &["test", "tests"]),
    icon("\u{f489}", &[], &["scripts"]),
    icon(
        "\u{f1064}",
        &["tools", "herramientas", "utils", "utilidades"],
        &[],
    ),
    icon("\u{f053d}", &["vendor", "third_party", "third-party"], &[]),
    icon("\u{e5fa}", &[], &["node_modules", ".npm"]),
    icon("\u{f0320}", &[".venv", ".virtualenvs"], &["venv"]),
    icon("\u{e606}", &["python"], &["__pycache__"]),
    icon("\u{e627}", &["go", "golang"], &[]),
    icon("\u{e68b}", &["rust"], &[".cargo", ".rustup"]),
    icon("\u{f308}", &["docker", ".docker", "containers"], &[]),
    icon(
        "\u{e5fc}",
        &["dotfiles", ".dotfiles", "configs"],
        &[".config", "config", "etc"],
    ),
    icon("\u{f10b5}", &[".local"], &[]),
    icon("\u{f00e8}", &[], &[".cache", "cache"]),
    icon("\u{f08ac}", &[], &[".ssh"]),
    icon("\u{f0bc4}", &[".gnupg"], &[]),
    icon("\u{f051f}", &["tmp", "temp", "temporal", "temporales"], &[]),
    icon(
        "\u{f006f}",
        &["backup", "respaldo", "respaldos"],
        &["backups"],
    ),
    icon("\u{f1085}", &["log", "logs"], &[]),
    icon("\u{f01bc}", &["db", "database", "databases"], &[]),
    icon("\u{f048b}", &["server", "servers", "servidores"], &[]),
    icon("\u{f015f}", &["cloud", "nube"], &[]),
    icon(
        "\u{f037a}",
        &["vm", "vms", "virtualbox vms", "virtual machines"],
        &[],
    ),
    icon("\u{f0025}", &["iso", "isos"], &[]),
    // Who breaks them.
    icon("\u{f21b}", &["hack", "hacks", "hacking"], &[]),
    icon("\u{f01a7}", &["htb", "hackthebox"], &[]),
    icon("\u{f07b5}", &["thm", "tryhackme"], &[]),
    icon("\u{f024}", &["ctf", "ctfs"], &[]),
    icon("\u{f13da}", &["pentest", "pentests", "pentesting"], &[]),
    icon("\u{f00e4}", &["bounty", "bugbounty", "bug-bounty"], &[]),
    icon(
        "\u{f1218}",
        &[
            "engagement",
            "engagements",
            "client",
            "clients",
            "cliente",
            "clientes",
        ],
        &[],
    ),
    icon(
        "\u{f04fe}",
        &["target", "targets", "objetivo", "objetivos"],
        &[],
    ),
    icon("\u{f1276}", &["scan", "scans", "escaneo", "escaneos"], &[]),
    icon("\u{f0437}", &["nmap"], &[]),
    icon("\u{f0726}", &["loot", "botin", "botín"], &[]),
    icon(
        "\u{f0306}",
        &["creds", "credentials", "credenciales", "keys", "llaves"],
        &[],
    ),
    icon("\u{f0423}", &["hash", "hashes"], &[]),
    icon("\u{f061d}", &["wordlist", "wordlists", "diccionarios"], &[]),
    icon("\u{f10d4}", &["seclists"], &[]),
    icon("\u{f0391}", &["payload", "payloads"], &[]),
    icon("\u{f0691}", &["exploit", "exploits", "poc", "pocs"], &[]),
    icon("\u{f08a9}", &["shells", "revshells", "webshells"], &[]),
    icon("\u{f140b}", &["burp", "burpsuite"], &[]),
    icon(
        "\u{f0215}",
        &["report", "reports", "reporte", "reportes", "informes"],
        &[],
    ),
    icon("\u{f0237}", &["evidence", "evidencia", "evidencias"], &[]),
    icon("\u{f00a5}", &["recon", "osint", "reconocimiento"], &[]),
    icon("\u{f059f}", &["web", "webs", "www"], &[]),
    icon(
        "\u{f011c}",
        &["mobile", "movil", "móvil", "moviles", "móviles"],
        &[],
    ),
    icon("\u{e70e}", &["apk", "apks"], &[]),
    icon("\u{f0032}", &["android"], &[]),
    icon("\u{f179}", &["ios"], &[]),
    icon("\u{f17a}", &["windows"], &[]),
    icon("\u{f17c}", &["linux"], &[]),
    icon(
        "\u{f04aa}",
        &["ad", "activedirectory", "active-directory"],
        &[],
    ),
    icon("\u{f0582}", &["vpn", "vpns"], &[]),
    icon("\u{f06f3}", &["capture", "captures", "pcap", "pcaps"], &[]),
    icon("\u{f061a}", &["reversing", "firmware"], &[]),
    icon("\u{f068c}", &["malware"], &[]),
    icon("\u{f033e}", &["crypto", "cripto"], &[]),
    // Anybody.
    icon("\u{f108}", &["escritorio"], &["desktop"]),
    icon("\u{f024d}", &["descargas"], &["downloads"]),
    icon("\u{f1359}", &["musica", "música"], &["music"]),
    icon(
        "\u{f024f}",
        &["images", "imagenes", "imágenes"],
        &["pictures"],
    ),
    icon("\u{f03d}", &["vídeos"], &["videos"]),
    icon("\u{f0381}", &["movies", "peliculas", "películas"], &[]),
    icon("\u{f415}", &["publico", "público"], &["public"]),
    // `lsd` has the logo of a distribution.
    icon(
        "\u{f0cc2}",
        &["template", "templates", "plantilla", "plantillas"],
        &[],
    ),
    icon("\u{f0100}", &["photo", "photos", "foto", "fotos"], &[]),
    icon(
        "\u{f0e51}",
        &[
            "screenshots",
            "capturas",
            "capturas de pantalla",
            "pantallazos",
        ],
        &[],
    ),
    icon("\u{f0e09}", &["wallpaper", "wallpapers", "fondos"], &[]),
    icon("\u{f031}", &["fonts", ".fonts", "fuentes"], &[]),
    icon(
        "\u{f0116}",
        &["finance", "finances", "finanzas", "money", "dinero"],
        &[],
    ),
    icon(
        "\u{f0449}",
        &[
            "invoices", "receipts", "facturas", "recibos", "nomina", "nómina", "nominas", "nóminas",
        ],
        &[],
    ),
    icon(
        "\u{f00d6}",
        &["work", "trabajo", "office", "oficina", "business"],
        &[],
    ),
    icon(
        "\u{f0474}",
        &[
            "school",
            "escuela",
            "university",
            "universidad",
            "courses",
            "cursos",
        ],
        &[],
    ),
    icon("\u{f0899}", &["personal"], &[]),
    icon("\u{f0849}", &["family", "familia"], &[]),
    icon("\u{f05f6}", &["health", "salud"], &[]),
    icon("\u{f001d}", &["travel", "trips", "viajes"], &[]),
    icon("\u{f0297}", &["game", "games", "juego", "juegos"], &[]),
    icon("\u{f125f}", &["book", "books", "libro", "libros"], &[]),
    icon("\u{f082e}", &["note", "notes", "notas", "apuntes"], &[]),
    icon("\u{f01f0}", &["correo", "correos"], &["mail"]),
    icon("\u{f015}", &["casa"], &["home"]),
    icon("\u{f1f8}", &["trash", "papelera"], &[".trash"]),
];

/// By what is after the last dot. Of `lsd`'s, the ones in the samples.
const ENDS: &[Icon] = &[
    icon(
        "\u{f0306}",
        &["kdbx", "pfx", "p12", "ppk", "jks", "keystore", "keytab"],
        &["pem", "key"],
    ),
    icon("\u{f0516}", &["ccache", "kirbi"], &[]),
    icon("\u{f0582}", &["ovpn"], &[]),
    icon("\u{f06f3}", &["pcap", "pcapng", "cap"], &[]),
    icon("\u{f0437}", &["nmap", "gnmap", "nse"], &[]),
    icon("\u{f0423}", &["hash", "hashes", "ntds", "sam"], &[]),
    icon("\u{f489}", &[], &["sh"]),
    icon("\u{f15c}", &[], &["txt"]),
    icon("\u{e609}", &[], &["md"]),
    icon("\u{e60b}", &[], &["json"]),
    icon("\u{e606}", &[], &["py"]),
    icon("\u{f121}", &[], &["xml"]),
    icon("\u{f410}", &[], &["zip"]),
    icon("\u{e70e}", &[], &["apk"]),
];

/// The drawing that a name in lowercase has in a table.
fn find(table: &[Icon], name: &str) -> Option<&'static str> {
    let has = |icon: &&Icon| icon.ours.contains(&name) || icon.theirs.contains(&name);
    table.iter().find(has).map(|icon| icon.drawing)
}

/// What `[list.icons]` says of a name: the drawing itself, or the name of
/// something that already has the one that is wanted (`"loot"`).
fn meant(text: &str) -> Option<String> {
    let name = text.to_lowercase();
    if let Some(known) = find(NAMES, &name).or_else(|| find(ENDS, &name)) {
        return Some(known.to_owned());
    }
    let typed = Typed::new(text).ok()?;
    let one = typed.as_str().trim();
    let seen = one.chars().filter(|c| c.width() != Some(0)).count();
    (seen == 1).then(|| one.to_owned())
}

/// Why a pair of `[list.icons]` cannot be: `Finanzas`, `"*.nessus"` and what
/// goes beside them.
pub(crate) fn check(name: &str, text: &str) -> Result<(), &'static str> {
    let bad = |c: char| c.is_control() || c == '/';
    if name.is_empty() || name.contains(bad) {
        return Err("no es el nombre de una carpeta ni de un archivo");
    }
    if let Some(end) = name.strip_prefix('*') {
        let end = end.strip_prefix('.').unwrap_or_default();
        if end.is_empty() || end.contains(['.', '*']) {
            return Err("con asterisco solo va una extensión, como *.nessus");
        }
    }
    match meant(text) {
        Some(_) => Ok(()),
        None => Err("no es un ícono ni el nombre de algo que ya tenga uno, como loot"),
    }
}

/// What there is to draw beside each name, with yours over nosh's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icons {
    /// By the whole name and by the extension, in lowercase.
    names: BTreeMap<String, String>,
    ends: BTreeMap<String, String>,
}

impl Icons {
    /// `yours`: what `[list.icons]` says.
    pub fn new(yours: &BTreeMap<String, String>) -> Self {
        let own = |table: &[Icon]| {
            let pairs = table.iter().flat_map(|icon| {
                let pair = |name: &&str| ((*name).to_owned(), icon.drawing.to_owned());
                icon.ours.iter().map(pair)
            });
            pairs.collect::<BTreeMap<_, _>>()
        };
        let mut icons = Self {
            names: own(NAMES),
            ends: own(ENDS),
        };
        for (name, text) in yours {
            let Some(drawing) = meant(text) else { continue };
            let name = name.to_lowercase();
            match name.strip_prefix("*.") {
                Some(end) => icons.ends.insert(end.to_owned(), drawing),
                None => icons.names.insert(name, drawing),
            };
        }
        icons
    }

    /// What `lsd` has to be told, by the whole name and by the extension.
    pub fn told(&self) -> [(&'static str, &BTreeMap<String, String>); 2] {
        [("name", &self.names), ("extension", &self.ends)]
    }

    /// The drawing of a folder or a file; `None` when it has the one of its
    /// kind.
    pub fn of(&self, name: &str) -> Option<&str> {
        let whole = name.to_lowercase();
        let by_end = || {
            let end = Path::new(&whole).extension()?.to_str()?;
            let own = self.ends.get(end).map(String::as_str);
            own.or_else(|| find(ENDS, end))
        };
        let own = self.names.get(&whole).map(String::as_str);
        own.or_else(|| find(NAMES, &whole)).or_else(by_end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn with(yours: &[(&str, &str)]) -> Icons {
        let own = |(name, text): &(&str, &str)| ((*name).to_owned(), (*text).to_owned());
        Icons::new(&yours.iter().map(own).collect())
    }

    #[test]
    fn a_name_has_one_drawing_and_a_drawing_one_place() {
        for table in [NAMES, ENDS] {
            let (mut names, mut drawings) = (BTreeSet::new(), BTreeSet::new());
            for icon in table {
                assert!(drawings.insert(icon.drawing), "{:?}", icon.ours);
                assert_eq!(icon.drawing.chars().count(), 1);
                for name in icon.ours.iter().chain(icon.theirs) {
                    assert!(names.insert(*name), "{name}");
                    assert_eq!(name.to_lowercase(), *name, "lsd looks in lowercase");
                }
            }
        }
    }

    #[test]
    fn the_whole_name_goes_before_its_end() {
        let icons = with(&[]);
        for name in ["Dev", "dev", "DEV", "desarrollo"] {
            assert_eq!(icons.of(name), Some("\u{f0322}"), "{name}");
        }
        assert_eq!(icons.of("MÚSICA"), icons.of("Music"));
        assert_eq!(icons.of("Web.KDBX"), Some("\u{f0306}"));
        assert_eq!(icons.of(".git"), Some("\u{e5fb}"));
        assert_eq!(icons.of("olmeca"), None);
        // It is a hidden file, not something that ends in `pcap`.
        assert_eq!(icons.of(".pcap"), None);
    }

    #[test]
    fn yours_go_over_them() {
        let icons = with(&[
            ("Finanzas", "🏦"),
            ("Olmeca", "Loot"),
            (".git", "λ"),
            ("*.nessus", "scans"),
            ("*.md", "kdbx"),
        ]);
        assert_eq!(icons.of("finanzas"), Some("🏦"));
        assert_eq!(icons.of("finance"), Some("\u{f0116}"));
        assert_eq!(icons.of("OLMECA"), icons.of("loot"));
        assert_eq!(icons.of(".git"), Some("λ"));
        assert_eq!(icons.of("a.nessus"), icons.of("scans"));
        assert_eq!(icons.of("a.md"), Some("\u{f0306}"));
    }

    #[test]
    fn what_can_be_said() {
        for (name, text) in [
            ("Finanzas", "\u{f0116}"),
            ("Mis cosas", "loot"),
            (".secreto", "$"),
            ("*.nessus", "Scans"),
            ("notas.md", "⚙\u{fe0f}"),
        ] {
            assert_eq!(check(name, text), Ok(()), "{name} = {text}");
        }
        for (name, text) in [
            ("", "loot"),
            ("a/b", "loot"),
            ("*", "loot"),
            ("*.tar.gz", "loot"),
            ("*nessus", "loot"),
            ("x", ""),
            ("x", " "),
            ("x", "\n"),
            ("x", "plaid"),
            ("x", "$$"),
            ("x", "漢字"),
            ("x", "👩\u{200d}💻"),
        ] {
            assert!(check(name, text).is_err(), "{name} = {text}");
        }
    }
}
