//! `nosh eng`: the engagements, and what is in the one in force.

use super::{Desk, Done, pad, usage};
use crate::current::Current;
use crate::folder::{self, Engagement};
use crate::say::say;
use crate::target::{Rules, Target};
use std::io::{BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};

pub fn run(desk: &Desk, args: &[&str]) -> Done {
    match args {
        [] | ["show"] => show(desk, desk.engaged()?),
        ["show", name] => show(desk, exists(desk, name)?),
        ["list" | "ls"] => list(desk, false),
        ["list" | "ls", "--names"] => list(desk, true),
        ["new", name, rest @ ..] => new(desk, name, rest),
        ["use", name] => enter(desk, exists(desk, name)?),
        ["close"] => {
            desk.engaged()?;
            enter(desk, "")
        }
        ["rm", rest @ ..] => remove(desk, rest),
        ["set", pairs @ ..] if !pairs.is_empty() => set(desk, pairs),
        ["unset", names @ ..] if !names.is_empty() => unset(desk, names),
        ["scope"] => {
            desk.engaged()?;
            for line in desk.read()?.scope {
                println!("{line}");
            }
            Ok(())
        }
        ["scope", "add", lines @ ..] if !lines.is_empty() => scope(desk, lines, false),
        ["scope", "out", lines @ ..] if !lines.is_empty() => scope(desk, lines, true),
        ["scope", "rm", lines @ ..] if !lines.is_empty() => {
            desk.engaged()?;
            desk.change(|e| {
                e.scope
                    .retain(|s| !lines.contains(&s.strip_prefix('!').unwrap_or(s).trim()));
            })?;
            Ok(())
        }
        ["dir"] => {
            desk.engaged()?;
            println!("{}", desk.read()?.dir.display());
            Ok(())
        }
        ["dir", path] => {
            desk.engaged()?;
            let path = directory(path)?;
            desk.change(|e| e.dir = path)?;
            Ok(())
        }
        // The folder with its files.
        ["path"] => {
            println!("{}", desk.folder.of(desk.engaged()?).display());
            Ok(())
        }
        // `eng olmeca`
        [name] if folder::good_name(name) && desk.folder.exists(name) => enter(desk, name),
        _ => Err(usage(
            "eng new|use|show|rm NAME | list | close | set NAME=VALUE | unset NAME | scope [add|out|rm ...] | dir [PATH] | path",
        )),
    }
}

fn exists<'a>(desk: &Desk, name: &'a str) -> Result<&'a str, String> {
    if folder::good_name(name) && desk.folder.exists(name) {
        return Ok(name);
    }
    Err(format!("{name}: {}", say("no existe", "does not exist")))
}

fn directory(path: &str) -> Result<PathBuf, String> {
    let path = folder::expand(path).unwrap_or_else(|| PathBuf::from(path));
    std::fs::canonicalize(&path)
        .ok()
        .filter(|p| p.is_dir())
        .ok_or_else(|| {
            let reason = say("no es una carpeta", "is not a folder");
            format!("{}: {reason}", path.display())
        })
}

/// `eng new olmeca [--dir PATH] [--scope A,B]... [TARGET...]`
fn new(desk: &Desk, name: &str, rest: &[&str]) -> Done {
    if !folder::good_name(name) {
        let reason = say("no sirve como nombre", "cannot be a name");
        return Err(format!("{name}: {reason}"));
    }
    if desk.folder.exists(name) {
        return Err(format!("{name}: {}", say("ya existe", "is already there")));
    }
    let mut dir = None;
    let mut scope = Vec::new();
    let mut targets = Vec::new();
    let mut rest = rest.iter();
    while let Some(arg) = rest.next() {
        match *arg {
            "--dir" => dir = Some(directory(rest.next().copied().unwrap_or_default())?),
            "--scope" => {
                let list = rest.next().copied().unwrap_or_default();
                scope.extend(list.split(',').map(|s| s.trim().to_owned()));
            }
            text => match Target::parse(text) {
                Ok(target) => targets.push(target.text),
                Err(_) => {
                    let reason = say("no es un target", "is not a target");
                    return Err(format!("{text}: {reason}"));
                }
            },
        }
    }
    let dir = match dir {
        Some(dir) => dir,
        None => std::env::current_dir().map_err(|e| e.to_string())?,
    };
    desk.folder.create(name, &dir)?;
    desk.folder.edit(name, |e| {
        e.scope = scope;
        e.target = targets.first().cloned();
        e.targets = targets;
    })?;
    enter(desk, name)
}

/// Puts one in force, or none. The target of when there was none is forgotten:
/// it would come back, months later, when this one is closed.
fn enter(desk: &Desk, name: &str) -> Done {
    if desk.name != name && desk.folder.exists("") {
        desk.folder.edit("", |e| {
            e.target = None;
            e.targets.clear();
        })?;
    }
    desk.folder.set_current(name).map_err(|e| e.to_string())?;
    desk.tell();
    desk.bar(desk.folder.read(name)?.target.as_deref());
    Ok(())
}

fn remove(desk: &Desk, args: &[&str]) -> Done {
    let sure = args.iter().any(|a| matches!(*a, "-y" | "--yes"));
    let names: Vec<&str> = args
        .iter()
        .copied()
        .filter(|a| !a.starts_with('-'))
        .collect();
    let [name] = names[..] else {
        return Err(usage("eng rm NAME [--yes]"));
    };
    let name = exists(desk, name)?;
    if !sure && !confirm(desk, name)? {
        return Err(String::new());
    }
    if desk.name == name {
        enter(desk, "")?;
    }
    desk.folder.remove(name).map_err(|e| e.to_string())
}

/// Its log and its evidence go with it, and there is no way back.
fn confirm(desk: &Desk, name: &str) -> Result<bool, String> {
    if !std::io::stdin().is_terminal() {
        let reason = say("falta --yes", "--yes is missing");
        return Err(reason.to_owned());
    }
    print!(
        "{} {} [s/N] ",
        say("Borrar", "Delete"),
        desk.folder.of(name).display()
    );
    let _ = std::io::stdout().flush();
    let mut answer = String::new();
    std::io::stdin()
        .lock()
        .read_line(&mut answer)
        .map_err(|e| e.to_string())?;
    let answer = answer.trim().to_lowercase();
    Ok(["s", "si", "sí", "y", "yes"].contains(&answer.as_str()))
}

/// `eng set DOMAIN=olmeca.htb LPORT=4444`. `LHOST` fixed here wins over the
/// tunnel's, until it is taken out.
fn set(desk: &Desk, pairs: &[&str]) -> Done {
    let mut new = Vec::new();
    for pair in pairs {
        let (name, value) = pair
            .split_once('=')
            .ok_or_else(|| usage("eng set NAME=VALUE"))?;
        if name == "TARGET" {
            return Err(usage("target set IP|HOST"));
        }
        if !folder::good_variable(name) {
            let reason = say("no puede ser una variable", "cannot be a variable");
            return Err(format!("{name}: {reason}"));
        }
        new.push((name.to_owned(), value.to_owned()));
    }
    desk.change(|e| e.vars.extend(new))?;
    Ok(())
}

fn unset(desk: &Desk, names: &[&str]) -> Done {
    desk.change(|e| e.vars.retain(|name, _| !names.contains(&name.as_str())))?;
    Ok(())
}

fn scope(desk: &Desk, lines: &[&str], out: bool) -> Done {
    desk.engaged()?;
    let mut new = Vec::new();
    for line in lines.iter().map(|l| l.trim()) {
        let bare = line.strip_prefix('!').unwrap_or(line).trim();
        let is_out = out || line.starts_with('!');
        if is_out && Rules::place(bare).is_none() {
            let reason = say(
                "no es una IP, red o dominio",
                "is not an IP, network or domain",
            );
            return Err(format!("{bare}: {reason}"));
        }
        new.push(if is_out {
            format!("!{bare}")
        } else {
            bare.to_owned()
        });
    }
    desk.change(|e| {
        for line in new {
            if !e.scope.contains(&line) {
                e.scope.push(line);
            }
        }
    })?;
    Ok(())
}

fn list(desk: &Desk, names: bool) -> Done {
    let all = desk.folder.names();
    if names || !desk.ink.colored() {
        for name in all {
            println!("{name}");
        }
        return Ok(());
    }
    let width = all.iter().map(|n| n.chars().count()).max().unwrap_or(0);
    for name in all {
        let engagement = desk.folder.read(&name).unwrap_or_default();
        let kind = if name == desk.name { "var.mine" } else { "key" };
        println!(
            "{}  {}  {}",
            desk.ink.paint(kind, &pad(&name, width)),
            desk.ink
                .paint("comment", engagement.created.get(..10).unwrap_or("")),
            desk.ink.paint("path", &short(&engagement.dir)),
        );
    }
    Ok(())
}

fn show(desk: &Desk, name: &str) -> Done {
    let engagement: Engagement = desk.folder.read(name)?;
    let ink = &desk.ink;
    println!(
        "{}  {}",
        ink.paint("var.mine", name),
        ink.paint("path", &short(&engagement.dir))
    );
    let vars = if name == desk.name {
        Current::read(&desk.settings).vars
    } else {
        engagement.vars.clone()
    };
    let scope = say("alcance", "scope");
    let width = vars
        .keys()
        .map(|k| k.len())
        .chain([scope.chars().count(), "targets".len()])
        .max()
        .unwrap_or(0);
    let row = |label: &str, value: String| {
        println!("{}  {value}", ink.paint("key", &pad(label, width)));
    };
    for (name, value) in &vars {
        let kind = match name.as_str() {
            "LHOST" => "ip.mine",
            "TARGET" | "DOMAIN" | "URL" => "ip",
            _ => "prefix.value",
        };
        row(name, ink.paint(kind, value));
    }
    let blank = |i: usize, label: &'static str| if i == 0 { label } else { "" };
    for (i, target) in engagement.targets.iter().enumerate() {
        row(blank(i, "targets"), ink.paint("ip.mask", target));
    }
    for (i, line) in engagement.scope.iter().enumerate() {
        let bare = line.strip_prefix('!').unwrap_or(line);
        let kind = match Rules::place(bare) {
            Some(_) if bare.len() < line.len() => "outside",
            Some(_) => "ip.mask",
            None => "string",
        };
        row(blank(i, scope), ink.paint(kind, bare));
    }
    Ok(())
}

/// With `~` for the home.
pub fn short(path: &Path) -> String {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    match home
        .as_deref()
        .and_then(|home| path.strip_prefix(home).ok())
    {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Some(rest) => format!("~/{}", rest.display()),
        None => path.display().to_string(),
    }
}
