//! `scripts/install` and `scripts/uninstall`, in a home of the lab.

use crate::{peek, shell};
use nosh_lab::Home;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

/// Every file and folder of a home, by its path in it.
fn all(home: &Path) -> BTreeSet<String> {
    fn look(dir: &Path, home: &Path, found: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            found.insert(path.strip_prefix(home).unwrap().display().to_string());
            if entry.file_type().unwrap().is_dir() {
                look(&path, home, found);
            }
        }
    }
    let mut found = BTreeSet::new();
    look(home, home, &mut found);
    found
}

fn script(name: &str, args: &[&str], home: &Home) -> String {
    let output = Command::new(nosh_lab::repo().join("scripts").join(name))
        .args(args)
        .arg(home.path())
        .env("NOSH_INSTALL_BIN", nosh_lab::binary().unwrap())
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn what_is_installed_works_by_itself_and_leaves_no_trace() {
    let mut home = Home::empty().unwrap();
    if nosh_lab::binary().is_none() {
        return;
    }
    home.set("NOSH_BIN", "").set("NOSH_PIECES", "dir");
    home.write(".zshrc", "PS1='> '\nsource ~/.zshrc.local\n")
        .unwrap();
    home.write(".zshrc.local", "alias mine=true\n").unwrap();
    let before = all(home.path());

    let example = nosh_lab::repo().join("config/ejemplo-clasico.toml");
    let line = script("install", &["--config", example.to_str().unwrap()], &home);
    assert_eq!(line.trim().lines().count(), 1, "{line}");
    home.append(".zshrc.local", &line).unwrap();
    let Some(mut sh) = shell(&home) else {
        return;
    };
    // Everything is there: each file of the plugin, and the settings.
    let bin = home.path().join(".local/share/nosh/bin/nosh");
    assert_eq!(peek(&mut sh, "print $_nosh_bin"), bin.to_string_lossy());
    for name in [
        "_nosh_tpl_put",
        "_nosh_pick_files",
        "_nosh_hl_redraw",
        "_nosh_cmd_eng",
    ] {
        assert_eq!(
            peek(&mut sh, &format!("print $+functions[{name}]")),
            "1",
            "{name}"
        );
    }
    let first = home.path().join(".local/share/nosh/zsh/nosh.instant.zsh");
    assert!(first.exists(), "the one of the first moment too");
    sh.type_text("cat 10.10.10.5");
    assert_eq!(
        sh.look("10.10.10.5").unwrap().fg,
        "#fab550",
        "with a blue accent, gold and not pink"
    );
    assert!(sh.text().contains('\u{f303}') || Path::new("/.dockerenv").exists());
    // Again over it, with the shell open: what is already set stays.
    home.write(".config/nosh/config.toml", "accent = \"green\"\n")
        .unwrap();
    script("install", &["--config", example.to_str().unwrap()], &home);
    let settings = home.path().join(".config/nosh/config.toml");
    assert_eq!(
        std::fs::read_to_string(&settings).unwrap(),
        "accent = \"green\"\n"
    );
    sh.run("eng new olmeca 10.10.11.42");
    let daemon = home.daemon().unwrap();
    drop(sh);

    // Out: the work stays, and nothing else.
    let said = script("uninstall", &[], &home);
    let work = ".local/share/nosh/engagements";
    assert_eq!(said.trim(), home.path().join(work).to_string_lossy());
    assert!(
        home.path()
            .join(work)
            .join("olmeca/engagement.toml")
            .exists()
    );
    assert!(
        !Path::new(&format!("/proc/{daemon}/exe")).exists(),
        "its daemon went"
    );
    script("uninstall", &["--engagements"], &home);
    let left: Vec<String> = all(home.path())
        .into_iter()
        // Of the session, and of zsh itself.
        .filter(|p| !p.starts_with("run/") && !before.contains(p))
        .collect();
    assert!(left.is_empty(), "{left:?}");
    let local = std::fs::read_to_string(home.path().join(".zshrc.local")).unwrap();
    assert_eq!(local, "alias mine=true\n");
    let mut sh = shell(&home).unwrap();
    assert_eq!(
        peek(
            &mut sh,
            "print $+functions[nosh] ${(k)functions[(I)_nosh*]}"
        ),
        "0"
    );
}

#[test]
fn a_real_home_is_not_touched_by_mistake() {
    let mine = std::env::var("HOME").unwrap_or_default();
    for name in ["install", "uninstall"] {
        let output = Command::new(nosh_lab::repo().join("scripts").join(name))
            .arg(&mine)
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert!(said.contains("is a real home"), "{said}");
    }
}
