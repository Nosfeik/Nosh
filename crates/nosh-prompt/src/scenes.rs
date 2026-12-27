//! The day of a pentester in made-up situations: what the configurator shows
//! and what the design was drawn with.

use crate::facts::{Changes, Facts, Folder, Git, Head, Part, Place, Tunnel};

/// A situation, and the command being written in it.
#[derive(Debug, Clone)]
pub struct Scene {
    pub name: &'static str,
    pub facts: Facts,
    pub command: &'static str,
}

const TARGET: &str = "10.10.11.42";

/// A path with some folders that are not to be cut.
fn folder(path: &str, whole: &[&str], place: Place) -> Folder {
    let names: Vec<&str> = path.split('/').collect();
    let part = |(at, name): (usize, &&str)| {
        let anchor = at == 0 || at + 1 == names.len() || whole.contains(name);
        let short: String = name.chars().take(1).collect();
        Part {
            name: (*name).to_owned(),
            short: (!anchor && name.len() > 1).then_some(short),
            anchor,
        }
    };
    Folder {
        parts: names.iter().enumerate().map(part).collect(),
        place,
    }
}

pub fn scenes() -> Vec<Scene> {
    let here = |path: &str| folder(path, &["olmeca", "nosh"], Place::Open);
    let working = Facts {
        folder: here("~/olmeca/scans"),
        tunnel: Tunnel::Up("10.10.14.7".to_owned()),
        target: Some(TARGET.to_owned()),
        ..Facts::default()
    };
    let branch = Some(Git {
        head: Head::Branch("feat/impacket-creds".to_owned()),
        changes: Changes {
            changed: 1,
            ..Changes::default()
        },
        stale: false,
    });
    let scene = |name, facts, command| Scene {
        name,
        facts,
        command,
    };
    vec![
        scene(
            "Nada puesto",
            Facts {
                folder: folder("~", &[], Place::Home),
                ..Facts::default()
            },
            "nosh eng new olmeca",
        ),
        scene(
            "VPN arriba",
            Facts {
                folder: here("~/olmeca"),
                target: None,
                ..working.clone()
            },
            "target set 10.10.11.42",
        ),
        scene(
            "Con target",
            working.clone(),
            "nmap -sC -sV -p- $TARGET -oA full",
        ),
        scene(
            "Falló",
            Facts {
                failed: Some(1),
                ..working.clone()
            },
            "",
        ),
        scene(
            "Tardó",
            Facts {
                took: Some(252),
                ..working.clone()
            },
            "less full.nmap",
        ),
        scene(
            "Dos escaneos atrás",
            Facts {
                jobs: 2,
                ..working.clone()
            },
            "tail -f ferox.log",
        ),
        scene(
            "Se cayó la VPN",
            Facts {
                tunnel: Tunnel::Down("tun0".to_owned()),
                ..working.clone()
            },
            "",
        ),
        scene(
            "En Exegol, orden larga",
            Facts {
                container: Some("hacking".to_owned()),
                ..working.clone()
            },
            "impacket-GetUserSPNs olmeca.htb/svc_web:Otono2026 -dc-ip 10.10.11.42",
        ),
        scene(
            "En Exegol",
            Facts {
                container: Some("hacking".to_owned()),
                ..working.clone()
            },
            "",
        ),
        scene(
            "Por SSH en la víctima",
            Facts {
                folder: here("/var/www/html"),
                remote: Some("www-data@web01".to_owned()),
                ..Facts::default()
            },
            "ll config.php",
        ),
        scene(
            "Root",
            Facts {
                folder: here("/etc"),
                root: true,
                ..Facts::default()
            },
            "nvim hosts",
        ),
        scene(
            "Fuera de la carpeta del engagement",
            Facts {
                folder: here("/tmp"),
                outside: Some("olmeca".to_owned()),
                ..working.clone()
            },
            "python poc.py",
        ),
        scene(
            "En un repo",
            Facts {
                folder: here("~/Dev/nosh/crates"),
                git: branch.clone(),
                ..Facts::default()
            },
            "cargo test",
        ),
    ]
}

/// The one drawn in 46 columns.
pub fn narrow() -> Scene {
    let mut scenes = scenes();
    let mut scene = scenes.remove(2);
    scene.name = "46 columnas";
    scene.facts.folder = folder("~/olmeca/exploits/webapp", &["olmeca"], Place::Open);
    scene.facts.git = scenes.pop().and_then(|repo| repo.facts.git);
    scene.command = "python poc.py";
    scene
}
