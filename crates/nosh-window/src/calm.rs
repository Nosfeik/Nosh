//! Whether things should move: `NOSH_MOTION`, or else what the desktop says.

use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc::{Receiver, channel};

/// `NOSH_MOTION=0`, or a desktop whose settings files say so.
pub fn still() -> bool {
    match std::env::var("NOSH_MOTION").as_deref() {
        Ok("0" | "false" | "off" | "no") => return true,
        Ok(text) if !text.is_empty() => return false,
        _ => {}
    }
    let home = || Some(std::path::PathBuf::from(std::env::var_os("HOME")?).join(".config"));
    let config = std::env::var_os("XDG_CONFIG_HOME").filter(|v| !v.is_empty());
    let Some(config) = config.map(Into::into).or_else(home) else {
        return false;
    };
    said_by_files(&config)
}

/// GTK's settings, and those of KDE.
fn said_by_files(config: &Path) -> bool {
    let has = |file: &str, key: &str, off: &[&str]| {
        let text = std::fs::read_to_string(config.join(file)).unwrap_or_default();
        text.lines().any(|line| {
            let pair = line.split_once('=').map(|(k, v)| (k.trim(), v.trim()));
            pair.is_some_and(|(k, v)| k == key && off.contains(&v))
        })
    };
    let gtk = ["0", "false"];
    has("gtk-4.0/settings.ini", "gtk-enable-animations", &gtk)
        || has("gtk-3.0/settings.ini", "gtk-enable-animations", &gtk)
        || has("kdeglobals", "AnimationDurationFactor", &["0"])
}

/// GNOME has it in a database of its own, and it is asked for meanwhile: the
/// window does not wait for the answer.
pub fn ask_gnome() -> Option<Receiver<bool>> {
    let gnome = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.contains("GNOME"));
    let said = std::env::var_os("NOSH_MOTION").is_some_and(|v| !v.is_empty());
    if !gnome || said {
        return None;
    }
    let (tell, told) = channel();
    std::thread::spawn(move || {
        let out = Command::new("gsettings")
            .args(["get", "org.gnome.desktop.interface", "enable-animations"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output();
        let still = out.is_ok_and(|out| out.stdout.starts_with(b"false"));
        let _ = tell.send(still);
    });
    Some(told)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_files_of_a_desktop_say_it() {
        let dir = std::env::temp_dir().join(format!("nosh-calm-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("gtk-4.0")).unwrap();
        assert!(!said_by_files(&dir));
        let file = dir.join("gtk-4.0/settings.ini");
        std::fs::write(&file, "[Settings]\ngtk-enable-animations = 1\n").unwrap();
        assert!(!said_by_files(&dir));
        std::fs::write(&file, "[Settings]\ngtk-enable-animations=0\n").unwrap();
        assert!(said_by_files(&dir));
        std::fs::remove_file(&file).unwrap();
        std::fs::write(dir.join("kdeglobals"), "[KDE]\nAnimationDurationFactor=0\n").unwrap();
        assert!(said_by_files(&dir));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
