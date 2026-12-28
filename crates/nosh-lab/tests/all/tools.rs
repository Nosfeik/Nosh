//! `lsd` and `bat` in the palette: what they write is what nosh draws, and
//! what was there before comes back.

use nosh_config::{Depth, Mode};
use nosh_lab::tools::{GROUPS, dressed, now, olmeca, screen, settings};
use nosh_lab::{Home, Shell};
use nosh_tools::{Sample, Wear, What, Yours, names};
use std::os::unix::fs::PermissionsExt;

/// `None` where there is no zsh, no binary, or not both programs.
fn home(settings: &str) -> Option<Home> {
    let there = |name: &str| {
        let folders = ["/usr/bin", "/usr/local/bin"];
        folders
            .iter()
            .any(|f| std::path::Path::new(f).join(name).is_file())
    };
    if !there("zsh") || !there("lsd") || !there("bat") || nosh_lab::binary().is_none() {
        return None;
    }
    let mut home = Home::plain().unwrap();
    home.set("NOSH_TOOLS", "1");
    home.real(nosh_lab::HARMLESS).unwrap();
    home.write(".config/nosh/config.toml", settings).unwrap();
    Some(home)
}

/// Each letter with its colors, a row at a time.
fn cells(screen: &vt100::Screen, rows: u16) -> Vec<Vec<String>> {
    let columns = screen.size().1;
    let row = |row| {
        let cell = |column| {
            let cell = screen.cell(row, column).unwrap();
            let text = cell.contents();
            if text.trim().is_empty() {
                return String::new();
            }
            let bold = if cell.bold() { "b" } else { "" };
            let line = if cell.underline() { "u" } else { "" };
            format!("{text}{bold}{line} {:?}", cell.fgcolor())
        };
        (0..columns).map(cell).collect()
    };
    (0..rows).map(row).collect()
}

#[track_caller]
fn same(shell: &Shell, drawn: &vt100::Screen, rows: usize, skip: impl Fn(usize, usize) -> bool) {
    let rows = u16::try_from(rows).unwrap();
    let (real, drawn) = (cells(shell.screen(), rows), cells(drawn, rows));
    let mut wrong = Vec::new();
    for (row, (real, drawn)) in real.iter().zip(&drawn).enumerate() {
        for (column, (a, b)) in real.iter().zip(drawn).enumerate() {
            if a != b && !skip(row, column) {
                wrong.push(format!("{row}:{column} `{a}` is drawn as `{b}`"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}\n{}", shell.text(), wrong.join("\n"));
}

/// Settings, colors of the terminal, and what is written after `lsd -l`.
const LOOKS: &[(&str, &str, Depth)] = &[
    ("theme = \"dark\"\n", "24", Depth::True),
    (
        "theme = \"light\"\naccent = \"purple\"\nlist-colors = \"soft\"\nlist-size = \"short\"\nlist-folders = \"first\"\n",
        "24",
        Depth::True,
    ),
    (
        "theme = \"dark\"\npalette = \"fosforo\"\nlist-columns = \"tiny\"\nlist-icons = \"none\"\nbat-grid = false\n",
        "256",
        Depth::Ansi256,
    ),
    (
        "theme = \"dark\"\nlist-date = \"relative\"\nlist-header = true\nlist-order = \"time\"\nbat-numbers = false\n",
        "16",
        Depth::Ansi16,
    ),
];

#[test]
fn what_is_drawn_is_what_they_write() {
    for (text, colors, depth) in LOOKS {
        let Some(mut home) = home(text) else { return };
        home.set("NOSH_COLORS", colors);
        let now = now();
        olmeca(&home, now).unwrap();
        let mut shell = dressed(&home, 40, 100).unwrap();
        shell.run("PS1=");
        let yours = Yours {
            user: shell.run("id -un").trim().to_owned(),
            ..Yours::default()
        };
        let config = settings(text).unwrap();
        let mode = config.look.theme.unwrap_or(Mode::Dark);
        let wear = Wear::new(&config, mode, *depth);
        let draw = |sample: Sample| sample.draw(&wear, &config, &yours, 100, now);

        for (command, sample) in [
            ("lsd -l", Sample::List),
            ("lsd --tree ../olmeca", Sample::Tree),
            (
                "cd ~/papeles; bat --paging=never puertos.sh",
                Sample::Script,
            ),
            ("bat --paging=never salida.json", Sample::Json),
        ] {
            shell.run(&format!("clear; {command}"));
            let lines = draw(sample);
            let drawn = screen(&lines, *depth, 40, 100);
            // How much a folder takes is up to the disk.
            let folders: Vec<bool> = lines
                .iter()
                .map(|l| {
                    sample == Sample::List
                        && l.iter().any(|p| {
                            p.1.ends_with(" loot")
                                || p.1.ends_with(" nmap")
                                || p.1 == "loot"
                                || p.1 == "nmap"
                        })
                })
                .collect();
            let wide = |at: usize| folders[at];
            let start = lines.iter().map(|l| {
                let mut at = 0;
                for piece in l {
                    if piece.1.ends_with(|c: char| c.is_ascii_digit()) && !piece.1.contains(' ') {
                        break;
                    }
                    at += piece.1.chars().count();
                }
                at
            });
            let start: Vec<usize> = start.collect();
            same(&shell, drawn.screen(), lines.len(), |row, column| {
                wide(row) && (start[row].saturating_sub(4)..start[row] + 8).contains(&column)
            });
        }
    }
}

/// Some for names, for one that nosh already has, and for an extension.
const DRAWN: &str = "\
[list.icons]
Olmeca = \"🏦\"
nmap = \"λ\"
\"*.nessus\" = \"Scans\"
\"Yes: \\\"no\\\"\" = \"kdbx\"
";

/// A folder with each name nosh has a drawing for, some of `lsd`'s own, and
/// yours: `lsd` draws each as nosh does.
#[test]
fn every_name_has_the_drawing_that_is_shown() {
    for more in [
        "theme = \"dark\"\n",
        "theme = \"light\"\n",
        "list-icons = \"unicode\"\n",
        "list-icons = \"none\"\n",
    ] {
        let text = format!("{more}{DRAWN}");
        let Some(home) = home(&text) else { return };
        olmeca(&home, now()).unwrap();
        let config = settings(&text).unwrap();
        let icons = nosh_config::Icons::new(&config.tools.drawn);
        let groups = GROUPS.iter().flat_map(|g| g.1).map(|n| (*n).to_owned());
        let mut folders: Vec<String> = groups.chain(["Olmeca".to_owned()]).collect();
        let there = |all: &[String], name: &str| all.iter().any(|n| n.to_lowercase() == *name);
        for name in icons.told()[0].1.keys() {
            if !there(&folders, name) {
                folders.push(name.clone());
            }
        }
        folders.push("cosas".to_owned());
        folders.push("cosas.nessus".to_owned());
        // One of each group, and yours, are told from any other folder.
        for name in ["dev", "Finanzas", "loot", "MÚSICA", "olmeca", "a.nessus"] {
            assert!(icons.of(name).is_some(), "{name}");
        }
        let mut all: Vec<(&str, What)> = folders.iter().map(|n| (n.as_str(), What::Dir)).collect();
        let root = home.path().join("carpetas");
        for name in &folders {
            std::fs::create_dir_all(root.join(name)).unwrap();
        }
        // The same names, of files: `lsd` does not tell them apart.
        let files = [
            ("cosas.txt", What::File),
            ("a.nessus", What::File),
            ("b.KDBX", What::File),
            ("web.pcap", What::File),
            ("suelto", What::File),
            ("corre", What::Exec),
        ];
        for (name, what) in files {
            let path = root.join(name);
            std::fs::write(&path, "").unwrap();
            let mode = if what == What::Exec { 0o755 } else { 0o644 };
            std::fs::set_permissions(&path, PermissionsExt::from_mode(mode)).unwrap();
            all.push((name, what));
        }
        for (name, what) in [("loot", What::File), ("build", What::Exec)] {
            let path = home.path().join("archivos").join(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            let mode = if what == What::Exec { 0o755 } else { 0o644 };
            std::fs::set_permissions(&path, PermissionsExt::from_mode(mode)).unwrap();
        }
        all.sort_by_key(|entry| entry.0.to_lowercase());

        let rows = u16::try_from(all.len() + 2).unwrap();
        let mut shell = dressed(&home, rows, 60).unwrap();
        shell.run("PS1=");
        let mode = config.look.theme.unwrap_or(Mode::Dark);
        let wear = Wear::new(&config, mode, Depth::True);
        let draw = |all: &[(&str, What)]| {
            let lines = names(&wear, &config, &Yours::default(), all);
            screen(&lines, Depth::True, rows, 60)
        };
        shell.run("clear; lsd -1AN ../carpetas");
        same(&shell, draw(&all).screen(), all.len(), |_, _| false);
        shell.run("clear; lsd -1AN ../archivos");
        let two = [("build", What::Exec), ("loot", What::File)];
        same(&shell, draw(&two).screen(), two.len(), |_, _| false);
    }
}

/// The value of something in the shell.
fn ask(shell: &mut Shell, what: &str) -> String {
    shell.run(&format!("print -r -- {what}")).trim().to_owned()
}

/// They are off until somebody asks for them.
const ALIASES: &str = "\
theme = \"dark\"
alias-ls = true
alias-ll = true
alias-la = true
alias-lt = true
alias-cat = true
";

const YOURS: &str = "\
export LS_COLORS='di=35:*.zip=31'
zstyle ':completion:*' list-colors ${(s.:.)LS_COLORS}
alias ls='lsd --group-dirs=first'
alias cat='bat'
la() { print mine }
PS1='> '
NOSH_PROMPT=0
source $NOSH_LAB_PLUGIN
";

#[test]
fn what_is_yours_is_left_alone_and_comes_back() {
    let Some(home) = home(ALIASES) else {
        return;
    };
    home.write(".zshrc", YOURS).unwrap();
    home.write(
        ".config/lsd/config.yaml",
        "size: short\nsymlink-arrow: '->'\n",
    )
    .unwrap();
    home.write(".config/lsd/colors.yaml", "user: 1\n").unwrap();
    home.write(".config/bat/config", "--style=numbers\n--theme=ansi\n")
        .unwrap();
    olmeca(&home, now()).unwrap();
    let mut shell = dressed(&home, 40, 120).unwrap();

    // Your aliases go on, with the colors of nosh and the rest as you have it.
    assert_eq!(ask(&mut shell, "$aliases[ls]"), "lsd --group-dirs=first");
    assert_eq!(ask(&mut shell, "$aliases[cat]"), "bat");
    assert_eq!(ask(&mut shell, "$+aliases[la]"), "0");
    assert_eq!(ask(&mut shell, "$aliases[lt]"), "lsd --tree --depth 3");
    shell.run("clear; ls -l");
    let list = shell.text();
    assert!(list.contains(" 52M ") && list.contains("hosts -> /etc/hosts"));
    assert_eq!(shell.look("loot").unwrap().fg, "#60a5fa");
    shell.run("clear; cat puertos.sh");
    let file = shell.text();
    assert!(
        file.contains("   1 #!/usr/bin/env bash") && !file.contains("File:"),
        "{file}"
    );
    assert_eq!(shell.look("done").unwrap().fg, "#93c5fd");
    // What is said by hand wins over the settings.
    shell.run("NOSH_BAT_GRID=1");
    shell.quiet(std::time::Duration::from_millis(200));
    shell.run("clear; cat puertos.sh");
    assert!(shell.text().contains("   1 \u{2502} #!/usr/bin/env bash"));
    shell.run("clear; cat -p puertos.sh");
    assert!(shell.text().starts_with("#!/usr/bin/env bash"));
    assert!(ask(&mut shell, "$LS_COLORS").starts_with("rs=0:"));
    let menu = "zstyle -g x ':completion:*' list-colors; print -r -- $x[1] $#x";
    assert!(shell.run(menu).trim().starts_with("rs=0 "));
    // Out of a terminal they are plain, as without nosh.
    assert_eq!(
        shell.run("cat puertos.sh | head -n 1").trim(),
        "#!/usr/bin/env bash"
    );
    assert_eq!(ask(&mut shell, "$HOME $XDG_CONFIG_HOME"), {
        let home = home.path().display();
        format!("{home} {home}/.config")
    });

    // Each one apart, and all of it.
    shell.run("NOSH_LSD=0");
    shell.until(5, |_| true);
    shell.quiet(std::time::Duration::from_millis(200));
    assert_eq!(ask(&mut shell, "$+functions[lsd] $+functions[bat]"), "0 1");
    shell.run("NOSH_TOOLS=0");
    assert_eq!(ask(&mut shell, "$+functions[lsd] $+functions[bat]"), "0 0");
    assert_eq!(ask(&mut shell, "$LS_COLORS ${(t)LS_COLORS}"), {
        "di=35:*.zip=31 scalar-export"
    });
    assert_eq!(shell.run(menu).trim(), "di=35 2");
    assert_eq!(ask(&mut shell, "$+aliases[lt] $aliases[ls]"), {
        "0 lsd --group-dirs=first"
    });
    shell.run("clear; ls -l");
    assert!(shell.text().contains(" 52M "));
    assert_eq!(shell.look("loot").unwrap().fg, "5");

    // Nothing was written in your folders.
    let read = |name: &str| std::fs::read_to_string(home.path().join(name)).unwrap();
    assert_eq!(read(".config/lsd/colors.yaml"), "user: 1\n");
    assert_eq!(
        read(".config/bat/config"),
        "--style=numbers\n--theme=ansi\n"
    );
    let mut names: Vec<_> = std::fs::read_dir(home.path().join(".config/lsd"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["colors.yaml", "config.yaml"]);
    assert!(!home.path().join(".cache/bat").exists());
}

#[test]
fn without_the_programs_nothing_happens() {
    let home = Home::plain().unwrap();
    home.real(&["sleep"]).unwrap();
    // `PATH` has stand-ins of both: a shell that has none of them.
    home.write(
        ".zshrc",
        "PS1='> '\nNOSH_PROMPT=0\nsource $NOSH_LAB_PLUGIN\npath=()\n",
    )
    .unwrap();
    let Some(mut shell) = crate::shell(&home) else {
        return;
    };
    shell.until(5, |_| true);
    shell.quiet(std::time::Duration::from_millis(300));
    let told = "$+functions[lsd] $+functions[bat] $+aliases[ls] $+aliases[cat]";
    assert_eq!(ask(&mut shell, told), "0 0 0 0");
    assert!(ask(&mut shell, "$LS_COLORS").starts_with("rs=0:"));
    assert!(!shell.text().contains("not found"), "{}", shell.text());
}

#[test]
fn git_reads_what_it_read() {
    let Some(home) = home("theme = \"dark\"\nlist-columns = \"git\"\n") else {
        return;
    };
    home.write(
        ".gitconfig",
        "[core]\n\texcludesfile = ~/.gitignore_global\n",
    )
    .unwrap();
    home.write(".gitignore_global", "*.pcap\n").unwrap();
    olmeca(&home, now()).unwrap();
    let mut shell = dressed(&home, 40, 120).unwrap();
    shell.run("git init -q; git add puertos.sh");
    shell.run("clear; lsd -l");
    let list = shell.text();
    let line = |name: &str| {
        let line = list.lines().find(|l| l.contains(name)).unwrap();
        line.to_owned()
    };
    assert!(line("captura.pcap").contains(" .I "), "{list}");
    assert!(line("id_rsa.pem").contains(" .? "), "{list}");
    assert!(line("puertos.sh").contains(" N. "), "{list}");
}
