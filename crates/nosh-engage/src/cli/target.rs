//! `nosh target`: the one in force, and the list.

use super::{Desk, Done, usage};
use crate::say::say;
use crate::target::{Bad, Rules, Scope, Target};

pub fn run(desk: &Desk, args: &[&str]) -> Done {
    match args {
        [] | ["list" | "ls"] => list(desk),
        ["set" | "use", target] => set(desk, target),
        ["add", targets @ ..] if !targets.is_empty() => add(desk, targets),
        ["rm" | "del", targets @ ..] if !targets.is_empty() => remove(desk, targets),
        ["clear"] => {
            desk.change(|e| e.target = None)?;
            Ok(())
        }
        // `target 10.10.10.5`
        [target] if !target.starts_with('-') && target.contains(['.', ':']) => set(desk, target),
        _ => Err(usage("target [set|add|rm IP|HOST] | list | clear")),
    }
}

/// Says why it is not one, or gives it.
fn parse(text: &str) -> Result<Target, String> {
    Target::parse(text).map_err(|bad| {
        let reason = match bad {
            Bad::Address => say("no es una dirección", "is not an address"),
            Bad::Name => say("no es una IP ni un nombre", "is not an IP nor a name"),
        };
        format!("{text}: {reason}")
    })
}

fn set(desk: &Desk, text: &str) -> Done {
    let target = parse(text)?;
    let after = desk.change(|e| {
        if !e.targets.contains(&target.text) && !desk.name.is_empty() {
            e.targets.push(target.text.clone());
        }
        e.target = Some(target.text.clone());
    })?;
    warn(desk, &target, &after.scope);
    Ok(())
}

fn add(desk: &Desk, texts: &[&str]) -> Done {
    let targets: Vec<Target> = texts.iter().map(|t| parse(t)).collect::<Result<_, _>>()?;
    let after = desk.change(|e| {
        for target in &targets {
            if !e.targets.contains(&target.text) {
                e.targets.push(target.text.clone());
            }
        }
    })?;
    for target in &targets {
        warn(desk, target, &after.scope);
    }
    Ok(())
}

/// Out of what was written as the scope. It is only said: you know better.
fn warn(desk: &Desk, target: &Target, scope: &[String]) {
    if Rules::new(scope).check(&target.place) == Scope::Out {
        eprintln!(
            "nosh: {} {} {}",
            target.text,
            say("está fuera del alcance de", "is out of the scope of"),
            desk.name
        );
    }
}

fn remove(desk: &Desk, texts: &[&str]) -> Done {
    // As it was written, or as nosh wrote it.
    let same = |known: &str, text: &str| {
        known == text || Target::parse(text).is_ok_and(|t| t.text == known)
    };
    let before = desk.read()?;
    let is = |known: &str| texts.iter().any(|t| same(known, t));
    for text in texts {
        let known = before.targets.iter().chain(&before.target);
        if !known.into_iter().any(|k| same(k, text)) {
            return Err(format!("{text}: {}", say("no está", "is not there")));
        }
    }
    desk.change(|e| {
        e.targets.retain(|t| !is(t));
        e.target = e.target.take().filter(|t| !is(t));
    })?;
    Ok(())
}

fn list(desk: &Desk) -> Done {
    let engagement = desk.read()?;
    let current = engagement.target.as_deref();
    let loose = current.filter(|c| !engagement.targets.iter().any(|t| t == c));
    for target in engagement.targets.iter().map(String::as_str).chain(loose) {
        if !desk.ink.colored() {
            println!("{target}");
        } else if Some(target) == current {
            println!("{}", desk.ink.paint("ip", target));
        } else {
            println!("{}", desk.ink.paint("key", target));
        }
    }
    Ok(())
}
