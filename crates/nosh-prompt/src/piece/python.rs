//! The Python that would run here: that of the virtual environment, of conda,
//! or, in a project of Python, what it asks for and the one there is.
//!
//! No Python is run to ask it: the version is in files, and one that came with
//! a project of somebody else could be anything.

use super::around::formats::value;
use super::around::language::{self, Asked, COST, Language};
use super::{Around, Does, Group, Icon, Kind, Opt, Said, Takes, Tones};
use nosh_config::Token;
use std::path::Path;

pub const KIND: Kind = Kind {
    title: ["Python", "Python"],
    group: Group::Language,
    cost: COST,
    does: Does::Find(find),
    icon: Icon::new("\u{e73c}").plain("py", "py").needed(),
    tones: Tones::new(Token::Var),
    word: ["con", "with"],
    vars: &[
        "VIRTUAL_ENV",
        "CONDA_DEFAULT_ENV",
        "CONDA_PREFIX",
        "PYENV_VERSION",
        "ASDF_PYTHON_VERSION",
        "MISE_PYTHON_VERSION",
    ],
    options: &[Opt::new("name", ["Nombre", "Name"], Takes::Flag, "true")],
    sample: "olmeca 3.13.1",
    ..Kind::NEW
};

const PYTHON: Language = Language {
    tools: &["python"],
    vars: &[
        "PYENV_VERSION",
        "ASDF_PYTHON_VERSION",
        "MISE_PYTHON_VERSION",
    ],
    files: &[".python-version"],
    project: &[
        "pyproject.toml",
        "requirements.txt",
        "setup.py",
        "setup.cfg",
        "Pipfile",
        "manage.py",
        "uv.lock",
    ],
    ends: &["py", "ipynb"],
    asks: |around| {
        // `requires-python = ">=3.11"`, or in Poetry and Pipenv `python = "^3.11"`.
        let text = around.read(&around.nearest(&["pyproject.toml", "Pipfile"])?)?;
        let found = value(&text, "project", "requires-python")
            .or_else(|| value(&text, "tool.poetry.dependencies", "python"))
            .or_else(|| value(&text, "requires", "python_version"))?;
        let least = found.starts_with(['>', '^', '~']);
        let found = short(found.trim_start_matches(['>', '^', '~', '=', ' ']))?;
        Some(if least {
            Asked::AtLeast(found)
        } else {
            Asked::Exactly(found)
        })
    },
    program: "python3",
    // `/usr/bin/python3` is a link to `python3.13`.
    own: |_, file| short(file.file_name()?.to_str()?.strip_prefix("python")?),
};

fn find(around: &Around) -> Option<Said> {
    let Some((name, version)) = environment(around).or_else(|| conda(around)) else {
        return language::find(around, &PYTHON);
    };
    let name = name.filter(|_| around.on("name") || version.is_none());
    Some(match (name, version) {
        (Some(name), Some(version)) => Said::new(format!("{name} {version}")).short(version),
        (Some(one), None) | (None, Some(one)) => Said::new(one),
        (None, None) => return None,
    })
}

/// The name of an environment and its version, as far as each is known.
type Found = (Option<String>, Option<String>);

/// `$VIRTUAL_ENV`, and what its `pyvenv.cfg` says.
fn environment(around: &Around) -> Option<Found> {
    let folder = Path::new(around.var("VIRTUAL_ENV")?);
    let text = around.read(&folder.join("pyvenv.cfg")).unwrap_or_default();
    let value = |key: &str| {
        text.lines().find_map(|line| {
            let (name, value) = line.split_once('=')?;
            (name.trim() == key).then(|| value.trim().trim_matches(['\'', '"']))
        })
    };
    let version = value("version").or_else(|| value("version_info"));
    let own = |folder: &Path| Some(folder.file_name()?.to_string_lossy().into_owned());
    let name = own(folder).filter(|name| !matches!(name.as_str(), ".venv" | "venv" | "env"));
    let name = value("prompt")
        .map(str::to_owned)
        .or(name)
        // `~/app/.venv` is the one of `app`.
        .or_else(|| own(folder.parent()?));
    Some((name, version.and_then(short)))
}

fn conda(around: &Around) -> Option<Found> {
    let name = around.var("CONDA_DEFAULT_ENV")?;
    // One without a name is a folder.
    let name = name.rsplit('/').next().unwrap_or(name);
    let packages = around
        .var("CONDA_PREFIX")
        .map(|p| Path::new(p).join("conda-meta"));
    let files = packages.and_then(|folder| std::fs::read_dir(folder).ok());
    let version = files.into_iter().flatten().flatten().find_map(|file| {
        // `python-3.12.4-h955ad1f_1.json`.
        let file = file.file_name();
        short(file.to_str()?.strip_prefix("python-")?.split('-').next()?)
    });
    Some((Some(name.to_owned()), version))
}

/// `3.13.1` out of `3.13.1.final.0`.
fn short(text: &str) -> Option<String> {
    let number = |part: &&str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let parts: Vec<&str> = text.trim().split('.').take_while(number).take(3).collect();
    (parts.len() > 1).then(|| parts.join("."))
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::says;
    use nosh_config::section::Piece;

    #[test]
    fn the_one_in_force() {
        let dir = std::env::temp_dir().join(format!("nosh-python-{}", std::process::id()));
        for folder in ["app/.venv", "app/src", "conda/conda-meta", "bin"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let write = |file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
        write(
            "app/.venv/pyvenv.cfg",
            "home = /usr/bin\nversion = 3.13.1\n",
        );
        write("conda/conda-meta/python-3.12.4-h955ad1f_1.json", "{}");
        write("bin/python3.11", "");
        let mode = std::os::unix::fs::PermissionsExt::from_mode(0o755);
        std::fs::set_permissions(dir.join("bin/python3.11"), mode).unwrap();
        std::os::unix::fs::symlink("python3.11", dir.join("bin/python3")).unwrap();
        let var = |name: &str, path: &str| format!("{name}={}", dir.join(path).display());
        let look = |vars: &[String], own: &[&str]| {
            let vars: Vec<&str> = vars.iter().map(String::as_str).collect();
            says(Piece::Python, &dir.join("app/src"), &vars, own).map(|s| s.text)
        };
        let system = [var("PATH", "bin")];
        assert_eq!(look(&system, &[]), None);
        assert_eq!(look(&system, &["show=always"]).as_deref(), Some("3.11"));
        let venv = [var("VIRTUAL_ENV", "app/.venv")];
        assert_eq!(look(&venv, &[]).as_deref(), Some("app 3.13.1"));
        assert_eq!(look(&venv, &["name=false"]).as_deref(), Some("3.13.1"));
        let conda = [
            "CONDA_DEFAULT_ENV=web".to_owned(),
            var("CONDA_PREFIX", "conda"),
        ];
        assert_eq!(look(&conda, &[]).as_deref(), Some("web 3.12.4"));
        // A project without an environment: the one of the system.
        write("app/requirements.txt", "impacket\n");
        assert_eq!(look(&system, &[]).as_deref(), Some("3.11"));
        write(
            "app/pyproject.toml",
            "[project]\nrequires-python = \">=3.10\"\n",
        );
        assert_eq!(look(&[], &[]).as_deref(), Some("3.10"));
        write("app/.python-version", "3.12\n");
        assert_eq!(look(&[], &[]).as_deref(), Some("3.12"));
        write("app/.python-version", "pentest-env\n");
        assert_eq!(look(&[], &[]).as_deref(), Some("pentest-env"));
        // Whoever gives a name cannot do anything with it.
        write("app/.venv/pyvenv.cfg", "prompt = '%F{red}$(id)'\n");
        assert_eq!(look(&venv, &[]).as_deref(), Some("%F{red}$(id)"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
