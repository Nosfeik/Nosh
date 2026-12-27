//! Engagements, targets and the log, in real shells.

use crate::{peek, shell};
use nosh_lab::{Home, SIGKILL, Shell, signal};
use std::path::PathBuf;
use std::time::Duration;

/// Types a line and runs it, without anything of the lab around it.
pub fn line(shell: &mut Shell, text: &str) {
    shell.type_text(text);
    shell.enter();
}

/// With the few programs whose real output these look at.
fn home() -> Home {
    let home = Home::plain().unwrap();
    home.real(&[
        "sh", "cat", "echo", "env", "grep", "head", "mkdir", "sleep", "stty", "tput",
    ])
    .unwrap();
    home
}

fn folder(home: &Home, name: &str) -> PathBuf {
    home.path().join(".local/share/nosh/engagements").join(name)
}

fn read(path: PathBuf) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

/// The lines of the log, by columns.
fn log(home: &Home, name: &str) -> Vec<Vec<String>> {
    read(folder(home, name).join("log.tsv"))
        .lines()
        .skip(1)
        .map(|l| l.split('\t').map(|f| f.trim().to_owned()).collect())
        .collect()
}

/// Whether a text is in any file of the home.
pub fn anywhere(home: &Home, text: &str) -> Option<PathBuf> {
    fn look(dir: &std::path::Path, text: &[u8]) -> Option<PathBuf> {
        for entry in std::fs::read_dir(dir).ok()?.flatten() {
            let path = entry.path();
            let kind = entry.file_type().ok()?;
            let found = if kind.is_dir() {
                look(&path, text)
            } else if kind.is_file() {
                let bytes = std::fs::read(&path).unwrap_or_default();
                let has = bytes.windows(text.len()).any(|w| w == text);
                has.then_some(path)
            } else {
                None
            };
            if found.is_some() {
                return found;
            }
        }
        None
    }
    look(home.path(), text.as_bytes())
}

#[test]
fn a_target_is_in_every_shell_at_once() {
    let home = home();
    let Some(mut one) = shell(&home) else {
        return;
    };
    let mut two = Shell::start(&home).unwrap();
    assert_eq!(peek(&mut two, "print -r -- \"[$TARGET]\""), "[]");
    // The same line sees it, and what it runs too.
    assert_eq!(
        peek(&mut one, "target set 10.10.11.42; env | grep ^TARGET"),
        "TARGET=10.10.11.42"
    );
    assert_eq!(peek(&mut two, "env | grep ^TARGET"), "TARGET=10.10.11.42");
    // One that opens later has it before its first line.
    let mut three = Shell::start(&home).unwrap();
    assert_eq!(peek(&mut three, "print $TARGET"), "10.10.11.42");

    line(&mut two, "eng new olmeca --scope 10.10.11.0/24 10.10.11.7");
    line(&mut two, "eng set DOMAIN=olmeca.htb");
    let all = "print -r -- $NOSH_ENG $TARGET $DOMAIN $NOSH_TARGETS $+NOSH_SECRET_1";
    assert_eq!(
        peek(&mut one, all),
        "olmeca 10.10.11.7 olmeca.htb 10.10.11.7 0"
    );
    // A warning, and it is set all the same.
    let said = peek(&mut one, "target set 10.10.12.9; print $TARGET");
    assert_eq!(
        said,
        "nosh: 10.10.12.9 está fuera del alcance de olmeca\n10.10.12.9"
    );
    assert_eq!(
        peek(&mut one, "target set 10.10.12.256 2>&1; print $TARGET")
            .lines()
            .last(),
        Some("10.10.12.9")
    );
    line(&mut three, "eng close");
    assert_eq!(
        peek(&mut two, "print -r -- \"[$TARGET$DOMAIN$NOSH_ENG]\""),
        "[]"
    );
}

#[test]
fn a_subshell_does_not_take_what_is_for_the_shell() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    assert_eq!(
        peek(
            &mut shell,
            "(target set 10.0.0.1; print in $TARGET); target set 10.0.0.2 | cat"
        ),
        "in 10.0.0.1"
    );
    assert_eq!(peek(&mut shell, "print $TARGET"), "10.0.0.2");
    assert_eq!(
        peek(&mut shell, "x=$(target list); print $x $TARGET"),
        "10.0.0.2 10.0.0.2"
    );
}

#[test]
fn with_strange_options() {
    let home = Home::empty().unwrap();
    home.real(&["echo"]).unwrap();
    home.write(
        ".zshrc",
        "PS1='> '\nHISTFILE=~/.h SAVEHIST=9 HISTSIZE=99\nsetopt inc_append_history ksh_arrays \
         sh_word_split warn_create_global glob_subst ksh_glob\nsource $NOSH_LAB_PLUGIN\n",
    )
    .unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    line(&mut shell, "eng new a 10.0.0.1; eng set X='a *'");
    line(&mut shell, "echo --password 'Clave 1' \"$X\"");
    assert!(
        shell.text().contains("--password Clave 1 a *"),
        "\n{}",
        shell.text()
    );
    line(&mut shell, "nosh log keep echo hola");
    let log = log(&home, "a");
    assert_eq!(
        log[0][7],
        "echo --password $NOSH_SECRET_1 \"$X\"",
        "\n{}",
        shell.text()
    );
    assert_eq!((log[1][3].as_str(), log[1][7].as_str()), ("0", "echo hola"));
    assert_eq!(read(folder(&home, "a").join("output/2.txt")).trim(), "hola");
    assert!(
        !shell.text().contains("_nosh"),
        "not a word:\n{}",
        shell.text()
    );
}

#[test]
fn what_was_in_the_shell_comes_back() {
    let home = home();
    home.append(".zshrc", "DOMAIN=mine.local\n").unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    line(&mut shell, "eng new a; eng set DOMAIN=a.htb X=1");
    assert_eq!(peek(&mut shell, "print $DOMAIN $X"), "a.htb 1");
    // Set by hand, it stays until somebody says another.
    line(&mut shell, "X=by-hand");
    line(&mut shell, "eng set Y=2");
    assert_eq!(peek(&mut shell, "print $X $Y"), "by-hand 2");
    line(&mut shell, "eng set X=3");
    assert_eq!(peek(&mut shell, "print $X"), "3");
    line(&mut shell, "eng close");
    assert_eq!(
        peek(&mut shell, "print -r -- $DOMAIN $+X $+Y"),
        "mine.local 0 0"
    );
}

#[test]
fn a_shell_without_a_daemon_does_not_keep_an_old_target() {
    let mut home = home();
    // Nothing calls for the daemon while one types.
    home.set("NOSH_HIGHLIGHT", "0");
    let Some(mut one) = shell(&home) else {
        return;
    };
    let mut two = Shell::start(&home).unwrap();
    line(&mut one, "target set 10.10.11.1");
    signal(home.daemon().unwrap(), SIGKILL);
    std::thread::sleep(Duration::from_millis(50));
    two.settle();
    // `nosh` brings another daemon, and `two` does not know it yet.
    home.nosh(&["target", "set", "10.10.11.2"]).unwrap();
    assert_eq!(peek(&mut two, "print $TARGET"), "10.10.11.2");
    assert_eq!(peek(&mut one, "print $TARGET"), "10.10.11.2");
}

#[test]
fn the_files_can_be_edited_by_hand() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    line(&mut shell, "eng new a 10.0.0.1");
    let file = folder(&home, "a").join("engagement.toml");
    let text = read(file.clone()).replace("target = \"10.0.0.1\"", "target = \"10.0.0.2\" # hoy");
    std::fs::write(&file, text).unwrap();
    // It is noticed with the next command.
    line(&mut shell, "true");
    assert_eq!(peek(&mut shell, "print $TARGET"), "10.0.0.2");
    line(&mut shell, "target add 10.0.0.3");
    assert!(read(file).contains("target = \"10.0.0.2\" # hoy"));
}

#[test]
fn the_desktop_bar_is_told() {
    let mut home = home();
    home.write("bar", "#!/bin/sh\necho \"$@\" >> ~/told\n")
        .unwrap();
    let bar = home.path().join("bar");
    std::fs::set_permissions(&bar, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    home.write(".config/nosh/config.toml", "nosbar = \"~/bar\"\n")
        .unwrap();
    home.set("X", "1");
    let Some(mut shell) = shell(&home) else {
        return;
    };
    let told = || read(home.path().join("told"));
    line(&mut shell, "target set https://a.htb:8443/x");
    line(&mut shell, "target add 10.0.0.9");
    line(&mut shell, "eng new x 10.0.0.1");
    line(&mut shell, "target clear");
    line(&mut shell, "eng close");
    std::thread::sleep(Duration::from_millis(50));
    assert_eq!(
        told(),
        "target set a.htb\ntarget set 10.0.0.1\ntarget clear\ntarget clear\n"
    );
}

#[test]
fn the_log_of_an_engagement() {
    let home = home();
    let Some(mut one) = shell(&home) else {
        return;
    };
    let mut two = Shell::start(&home).unwrap();
    line(&mut one, "echo before");
    line(&mut one, "eng new olmeca 10.10.11.42");
    line(&mut one, "mkdir -p scans; cd scans");
    line(&mut two, "sh -c 'exit 3'");
    line(&mut one, "sleep 0.2");
    line(&mut two, "curl -u ana:Verano2026 --version | head -1");
    line(&mut one, "note el 445 esta abierto");
    line(&mut one, "target set 10.10.11.43");
    line(&mut one, "printf 'a\\tb\\n'; false");
    line(&mut one, "nosh log off");
    line(&mut one, "echo paused");
    line(&mut two, "nosh log on");
    line(&mut two, "echo again");
    line(&mut two, "nosh log mark 3 Una espera");
    line(&mut two, "eng close");
    line(&mut two, "echo after");

    let log = log(&home, "olmeca");
    let said: Vec<(&str, &str, &str)> = log
        .iter()
        .map(|l| (l[3].as_str(), l[4].as_str(), l[7].as_str()))
        .collect();
    assert_eq!(
        said,
        [
            ("0", "10.10.11.42", "mkdir -p scans; cd scans"),
            ("3", "10.10.11.42", "sh -c 'exit 3'"),
            ("0", "10.10.11.42", "sleep 0.2"),
            (
                "0",
                "10.10.11.42",
                "curl -u ana:$NOSH_SECRET_1 --version | head -1"
            ),
            ("1", "10.10.11.43", "printf 'a\\\\tb\\\\n'; false"),
            ("0", "10.10.11.43", "echo again"),
        ]
    );
    let slept: f64 = log[2][2].parse().unwrap();
    assert!((0.19..1.0).contains(&slept), "{slept}");
    assert_eq!(log[0][6], home.path().to_string_lossy());
    assert_eq!(log[2][6], home.path().join("scans").to_string_lossy());
    assert_ne!(log[0][5], log[1][5], "two shells");
    assert!(log[0][5].starts_with("pts/") && log[0][5].ends_with(&one.pid().to_string()));

    let nosh = |args: &[&str]| home.nosh(args).unwrap();
    let show = nosh(&["log", "--eng", "olmeca", "--failed"]);
    assert_eq!(show.lines().count(), 3, "{show}");
    assert!(show.contains("× 3") && !show.contains("445"), "{show}");
    let show = nosh(&["log", "--eng", "olmeca", "--tool", "curl"]);
    assert!(show.lines().count() == 2 && show.contains("curl"), "{show}");
    let show = nosh(&["log", "--eng", "olmeca", "--target", "10.10.11.43"]);
    assert_eq!(show.lines().count(), 3, "{show}");
    let text = nosh(&["log", "export", "--eng", "olmeca"]);
    let at = |t: &str| {
        text.find(t)
            .unwrap_or_else(|| panic!("{t} is not in\n{text}"))
    };
    assert!(at("curl -u") < at("el 445 esta abierto") && at("el 445") < at("printf 'a"));
    assert!(at("### 3. Una espera") > at("## Evidencia"));
    drop((one, two));
    assert_eq!(anywhere(&home, "Verano2026"), None);
}

#[test]
fn a_terminal_that_is_closed_leaves_what_was_running() {
    let home = home();
    let Some(mut one) = shell(&home) else {
        return;
    };
    let mut two = Shell::start(&home).unwrap();
    line(&mut one, "eng new a");
    one.type_text("sleep 20");
    one.send(b"\r");
    two.type_text("sleep 21");
    two.send(b"\r");
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(log(&home, "a").len(), 2, "while they run");
    drop(one);
    signal(two.pid(), SIGKILL);
    drop(two);
    std::thread::sleep(Duration::from_millis(100));
    let log = log(&home, "a");
    assert_eq!((log[0][3].as_str(), log[0][7].as_str()), ("-", "sleep 20"));
    assert_ne!(log[0][2], "-", "how long it was there");
    // The one that died without a word was written down when it started.
    assert_eq!((log[1][2].as_str(), log[1][7].as_str()), ("-", "sleep 21"));
}

#[test]
fn the_end_of_a_command_outlives_the_daemon() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    line(&mut shell, "eng new a");
    shell.type_text("sleep 0.5; false");
    shell.send(b"\r");
    std::thread::sleep(Duration::from_millis(150));
    signal(home.daemon().unwrap(), SIGKILL);
    std::thread::sleep(Duration::from_millis(500));
    shell.settle();
    line(&mut shell, "echo x");
    let log = log(&home, "a");
    let said: Vec<(&str, &str)> = log.iter().map(|l| (l[3].as_str(), l[7].as_str())).collect();
    assert_eq!(said, [("1", "sleep 0.5; false"), ("0", "echo x")]);
}

#[test]
fn the_output_of_one_command_is_kept() {
    let home = home();
    home.append(
        ".zshrc",
        "path=( ~/bin $path ) HISTFILE=~/.zsh_history SAVEHIST=99\n",
    )
    .unwrap();
    home.write(
        "bin/nxc",
        "#!/bin/sh\n[ -t 1 ] && printf '\\033[32mterminal\\033[0m %s\\n' \"$(tput cols)\"\necho \"[+] ana:$3\"\nexit 4\n",
    )
    .unwrap();
    let tool = home.path().join("bin/nxc");
    std::fs::set_permissions(&tool, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    line(&mut shell, "eng new a");
    line(
        &mut shell,
        "nosh log keep nxc smb -p Verano2026; echo \"code $?\"",
    );
    assert!(shell.text().contains("terminal 160"), "\n{}", shell.text());
    assert!(
        shell.text().contains("ana:Verano2026"),
        "on the screen it is all there"
    );
    assert!(shell.text().contains("code 4"));
    let kept = read(folder(&home, "a").join("output/1.txt"));
    assert_eq!(
        kept.replace('\r', ""),
        "\u{1b}[32mterminal\u{1b}[0m 160\n[+] ana:$NOSH_SECRET\n"
    );
    assert_eq!(
        log(&home, "a")[0][7],
        "nxc smb -p $NOSH_SECRET_1; echo \"code $?\""
    );

    // What is typed reaches it, and Ctrl+C ends it.
    shell.type_text("keep cat");
    shell.send(b"\r");
    shell.quiet(Duration::from_millis(100));
    shell.type_text("hola");
    shell.send(b"\r");
    shell.quiet(Duration::from_millis(100));
    shell.send(b"\x03");
    shell.quiet(Duration::from_millis(150));
    assert_eq!(peek(&mut shell, "stty -a | grep -o ' echo '"), "echo");
    let two = log(&home, "a");
    assert_eq!((two[1][3].as_str(), two[1][7].as_str()), ("130", "cat"));
    assert!(read(folder(&home, "a").join("output/2.txt")).contains("hola"));

    // Of the last one: the line is left ready, and nosh does not run it.
    line(&mut shell, "echo otra");
    line(&mut shell, "nosh log keep");
    assert!(
        shell
            .text()
            .trim_end()
            .ends_with("> nosh log keep echo otra"),
        "\n{}",
        shell.text()
    );
    shell.enter();
    let last = log(&home, "a").last().unwrap().clone();
    assert_eq!(last[7], "echo otra");
    let kept = read(folder(&home, "a").join(format!("output/{}.txt", last[0])));
    assert_eq!(kept.trim(), "otra");
    drop(shell);
    assert_eq!(anywhere(&home, "Verano2026"), None);
}

#[test]
fn an_engagement_is_deleted_only_when_told_so() {
    let home = home();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    line(&mut shell, "eng new a; eng new b");
    shell.type_text("eng rm a");
    shell.send(b"\r");
    shell.quiet(Duration::from_millis(100));
    shell.send(b"\r");
    shell.quiet(Duration::from_millis(100));
    assert_eq!(peek(&mut shell, "nosh eng list --names"), "a\nb");
    shell.type_text("eng rm b");
    shell.send(b"\r");
    shell.quiet(Duration::from_millis(100));
    shell.send(b"s\r");
    shell.quiet(Duration::from_millis(100));
    assert_eq!(
        peek(
            &mut shell,
            "nosh eng list --names; print -r -- \"[$NOSH_ENG]\""
        ),
        "a\n[]"
    );
}
