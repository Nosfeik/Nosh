//! `nosh config import`: the prompt somebody had in powerlevel10k, in nosh's
//! settings. The old file is only read ([`read`]); what it says is looked for
//! among what nosh has ([`map`]).

pub mod map;
pub mod read;

pub use map::{Import, Said};
pub use read::Old;

use nosh_config::section::{Config, Piece};
use nosh_config::{File, Problem};
use nosh_prompt::piece::kind;
use nosh_spec::Lang;
use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

/// `nosh config import [FILE] [--write]`. `settings`: nosh's own file.
pub fn cli(args: &[String], settings: &Path) -> ExitCode {
    let (flags, files): (Vec<&str>, Vec<&str>) = args
        .iter()
        .map(String::as_str)
        .partition(|a| a.starts_with('-'));
    let write = match flags[..] {
        [] => false,
        ["--write"] => true,
        _ => return usage(),
    };
    let file = match files[..] {
        [] => theirs(),
        [file] => Some(PathBuf::from(file)),
        _ => return usage(),
    };
    let Some(file) = file else {
        return usage();
    };
    let old = match std::fs::read(&file) {
        Ok(bytes) => Old::read(&String::from_utf8_lossy(&bytes)),
        Err(error) => {
            eprintln!("{}: {error}", file.display());
            return ExitCode::FAILURE;
        }
    };
    if old.is_empty() {
        let why = Lang::chosen().say(
            "no es una configuración de powerlevel10k",
            "it is not a powerlevel10k configuration",
        );
        eprintln!("{}: {why}", file.display());
        return ExitCode::FAILURE;
    }
    let own = File::open(settings).or_else(|problem: Problem| {
        // To look at it, no file is needed.
        if write {
            Err(problem)
        } else {
            File::of(settings, "")
        }
    });
    let mut own = match own {
        Ok(own) => own,
        Err(problem) => {
            eprintln!("{}:{problem}", settings.display());
            return ExitCode::FAILURE;
        }
    };
    let import = map::map(&old, own.config());
    print!("{}", report(&import, Lang::chosen()));
    if !write {
        return ExitCode::SUCCESS;
    }
    own.choose(|config| *config = import.config);
    if let Err(error) = own.save() {
        eprintln!("{}: {error}", settings.display());
        return ExitCode::FAILURE;
    }
    println!("\n{}", settings.display());
    ExitCode::SUCCESS
}

fn usage() -> ExitCode {
    eprintln!("nosh config import [FILE] [--write]");
    ExitCode::from(2)
}

/// The file powerlevel10k reads, if nobody says which.
fn theirs() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    let said = set("POWERLEVEL9K_CONFIG_FILE").map(PathBuf::from);
    said.or_else(|| Some(PathBuf::from(set("HOME")?).join(".p10k.zsh")))
}

/// The settings as they would be in a file with nothing else.
pub fn settings(config: &Config) -> String {
    match File::of(Path::new(""), "") {
        Ok(mut file) => {
            file.choose(|own| *own = config.clone());
            file.text()
        }
        Err(_) => String::new(),
    }
}

/// What was understood, what was not, what is new, and the settings.
pub fn report(import: &Import, lang: Lang) -> String {
    let at = usize::from(matches!(lang, Lang::En));
    let mut out = String::new();
    let mut part = |title: Said, rows: &[(String, String)]| {
        if rows.is_empty() {
            return;
        }
        let wide = rows.iter().map(|r| r.0.chars().count()).max().unwrap_or(0);
        let _ = writeln!(out, "{}", title[at]);
        for (name, text) in rows {
            let row = format!("  {name:wide$}  {text}");
            let _ = writeln!(out, "{}", row.trim_end());
        }
        out.push('\n');
    };
    part(["Entendido", "Understood"], &import.kept);
    part(["Sin equivalente", "Nothing like it"], &missing(import, at));
    let named = |pieces: &[Piece]| {
        let row = |p: &Piece| (p.name().to_owned(), kind(*p).title[at].to_owned());
        pieces.iter().map(row).collect::<Vec<_>>()
    };
    part(
        ["Nuevo en tu prompt", "New in your prompt"],
        &named(&import.added),
    );
    let more: Vec<&str> = import.more.iter().map(|p| p.name()).collect();
    if !more.is_empty() {
        let title = ["También hay", "There is also"][at];
        let _ = writeln!(out, "{title}\n  {}\n", more.join(" "));
    }
    out + &settings(&import.config)
}

/// What was lost, together the ones lost for the same reason.
fn missing(import: &Import, at: usize) -> Vec<(String, String)> {
    const WIDE: usize = 24;
    let mut reasons: Vec<&str> = Vec::new();
    for (_, why) in &import.lost {
        if !reasons.contains(&why[at]) {
            reasons.push(why[at]);
        }
    }
    let mut rows = Vec::new();
    for why in reasons {
        let names = import.lost.iter().filter(|l| l.1[at] == why);
        let mut lines = vec![String::new()];
        for (name, _) in names {
            let last = lines.last().map_or(0, |line| line.chars().count());
            if last > 0 && last + 1 + name.chars().count() > WIDE {
                lines.push(String::new());
            }
            if let Some(line) = lines.last_mut() {
                if !line.is_empty() {
                    line.push(' ');
                }
                line.push_str(name);
            }
        }
        let whys = std::iter::once(why.to_owned()).chain(std::iter::repeat(String::new()));
        rows.extend(lines.into_iter().zip(whys));
    }
    rows
}

#[cfg(test)]
mod tests;
