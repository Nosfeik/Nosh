//! Prompts of real shells side by side, to choose among looks and palettes:
//!
//! ```bash
//! cargo run --release -p nosh-lab --example looks -- FILE.png COLUMN [-- COLUMN]...
//! ```
//!
//! A column is a theme (`dark`, `light`, or with the terminal's own colors,
//! `dark#282a36/f8f8f2`, `dark16` with the usual sixteen), some settings, and what goes in it, one under
//! another: `=a title`, `@FILE` for its text with its colors, or a prompt. A
//! prompt is what is done and then what is left written, with `;;` between
//! them; `60|` before it is how wide it is, `layout=islands|` its own look, and
//! `clean|`, `root|` and `ssh|` where it is. `work|` is a day of work: an
//! engagement of nosh's own, in a repository with all there can be in one, and
//! a Python.

use nosh_lab::{Home, Look, Picture, Scene, Shell};
use std::io;
use std::path::Path;
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// A network and names of its own, with a tunnel that is up.
const INSIDE: &str = r#"
if [ -z "$LAB_CLEAN" ]; then
  ip link add tun0 type dummy
  ip addr replace 10.10.14.7/23 dev tun0
  ip link set tun0 up
  ip route replace 10.10.0.0/16 dev tun0
fi
if [ -n "$LAB_HOST" ]; then
  mkdir -p "$HOME/etc" "$HOME/var/tmp" "$HOME/var/www/html"
  cp /etc/passwd /etc/group /etc/hosts /etc/os-release /etc/localtime "$HOME/etc" 2>/dev/null
  cp -r /etc/zsh "$HOME/etc" 2>/dev/null
  sed -i "s/^[^:]*:x:1000:/www-data:x:1000:/" "$HOME/etc/passwd"
  mount --bind "$HOME/etc" /etc
  mount --bind /var/tmp "$HOME/var/tmp" && mount --rbind "$HOME/var" /var
  hostname "$LAB_HOST"
fi
[ -n "$LAB_ROOT" ] && exec "$@"
exec unshare --user --map-user=1000 --map-group=1000 "$@"
"#;

/// The ones of xterm.
const SIXTEEN: [u32; 16] = [
    0x000000, 0xcd0000, 0x00cd00, 0xcdcd00, 0x1e60ee, 0xcd00cd, 0x00cdcd, 0xe5e5e5, 0x7f7f7f,
    0xff0000, 0x00ff00, 0xffff00, 0x5c5cff, 0xff00ff, 0x00ffff, 0xffffff,
];

const TARGET: &str = "TARGET=10.10.11.42 NOSH_ENG=olmeca NOSH_ENG_DIR=~/olmeca";

/// What is done first in a day of work.
const WORK: &[&str] = &[
    "cd ~/olmeca; eng new olmeca",
    "target set 10.10.11.42",
    "cd exploits/webapp; VIRTUAL_ENV=~/olmeca/.venv",
];

/// Tools that only write what the real one would, or nothing.
const TOOLS: &[(&str, &str)] = &[
    ("nxc", ""),
    ("nmap", ""),
    ("cargo", ""),
    ("curl", ""),
    ("ffuf", ""),
    ("nvim", ""),
    ("python", ""),
    ("proxychains4", ""),
];

fn home(theme: &str, settings: &str) -> io::Result<Home> {
    let mut home = Home::empty()?;
    home.write(".config/nosh/config.toml", settings)?;
    home.write(
        ".zshrc",
        "bindkey -e\nZLE_RPROMPT_INDENT=0\nalias ll='ls -l'\nsource $NOSH_LAB_PLUGIN\n",
    )?;
    for file in [
        "olmeca/scans/full.nmap",
        "olmeca/exploits/webapp/poc.py",
        "Dev/nosh/crates/nosh-prompt/tests/fixtures/x",
        "Dev/nosh/Cargo.toml",
    ] {
        home.write(file, "\n")?;
    }
    let repo = home.path().join("Dev/nosh");
    let git = |args: &[&str]| {
        Command::new("git")
            .args(["-c", "user.name=lab", "-c", "user.email=lab@lab"])
            .args(args)
            .current_dir(&repo)
            .output()
    };
    git(&["init", "-q", "-b", "feat/impacket-creds"])?;
    git(&["add", "-A"])?;
    git(&["commit", "-qm", "x"])?;
    home.write("Dev/nosh/Cargo.toml", "changed\n")?;
    work(&home)?;
    home.write(
        ".proxychains/proxychains.conf",
        "[ProxyList]\nsocks5 127.0.0.1 1080\n",
    )?;
    std::fs::write(home.path().join("olmeca/svc_web.ccache"), ticket())?;
    for (name, text) in TOOLS {
        home.tool(name, text)?;
    }
    home.real(&["cat", "ls", "sleep"])?;
    let light = theme.starts_with("light");
    if !settings.contains("theme") {
        home.set("NOSH_THEME", if light { "light" } else { "dark" });
    }
    Ok(home)
}

/// A repository with a commit that is not sent, something put away, and files
/// of each kind.
fn work(home: &Home) -> io::Result<()> {
    home.write("olmeca/.venv/pyvenv.cfg", "version = 3.13.1\n")?;
    let repo = home.path().join("olmeca/exploits");
    let git = |args: &str| {
        Command::new("git")
            .args(["-c", "user.name=lab", "-c", "user.email=lab@lab"])
            .args(args.split(' '))
            .current_dir(&repo)
            .output()
    };
    git("init -q -b feat/deserial")?;
    git("add -A")?;
    git("commit -qm one")?;
    git("update-ref refs/remotes/origin/feat/deserial HEAD")?;
    git("config remote.origin.url https://git.olmeca.htb/exploits")?;
    git("config remote.origin.fetch +refs/heads/*:refs/remotes/origin/*")?;
    git("config branch.feat/deserial.remote origin")?;
    git("config branch.feat/deserial.merge refs/heads/feat/deserial")?;
    git("commit -q --allow-empty -m two")?;
    home.write("olmeca/exploits/webapp/poc.py", "away\n")?;
    git("stash -q")?;
    home.write("olmeca/exploits/webapp/gadget.py", "new\n")?;
    git("add webapp/gadget.py")?;
    home.write("olmeca/exploits/webapp/poc.py", "changed\n")?;
    home.write("olmeca/exploits/webapp/notas.md", "x\n")
}

/// A Kerberos cache with a ticket of nobody, good for seven hours.
fn ticket() -> Vec<u8> {
    fn data(out: &mut Vec<u8>, bytes: &[u8]) {
        out.extend(u32::try_from(bytes.len()).unwrap_or(0).to_be_bytes());
        out.extend(bytes);
    }
    fn principal(out: &mut Vec<u8>, name: &[&str]) {
        out.extend(1u32.to_be_bytes());
        out.extend(u32::try_from(name.len()).unwrap_or(0).to_be_bytes());
        data(out, b"OLMECA.HTB");
        name.iter().for_each(|part| data(out, part.as_bytes()));
    }
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let until = now.map_or(0, |now| now.as_secs() + 7 * 3600 + 1800);
    let mut out = vec![5, 4, 0, 0];
    principal(&mut out, &["svc_web"]);
    principal(&mut out, &["svc_web"]);
    principal(&mut out, &["krbtgt", "OLMECA.HTB"]);
    out.extend(18u16.to_be_bytes());
    data(&mut out, &[0; 32]);
    for time in [1, 1, u32::try_from(until).unwrap_or(u32::MAX), 0] {
        out.extend(time.to_be_bytes());
    }
    // Neither flags, nor addresses, nor the ticket itself.
    out.extend([0; 5 + 4 + 4]);
    data(&mut out, b"");
    data(&mut out, b"");
    out
}

/// What is said of a prompt before it.
struct Asked<'a> {
    columns: u16,
    layout: Option<&'a str>,
    clean: bool,
    root: bool,
    ssh: bool,
    work: bool,
    /// What is done, and what is left written.
    steps: &'a str,
}

fn asked(prompt: &str) -> Asked<'_> {
    let mut asked = Asked {
        columns: 80,
        layout: None,
        clean: false,
        root: false,
        ssh: false,
        work: false,
        steps: prompt,
    };
    while let Some((word, more)) = asked.steps.split_once('|') {
        match (word, word.parse(), word.strip_prefix("layout=")) {
            ("clean", ..) => asked.clean = true,
            ("work", ..) => asked.work = true,
            ("root", ..) => (asked.clean, asked.root) = (true, true),
            ("ssh", ..) => (asked.clean, asked.ssh) = (true, true),
            (_, Ok(number), _) => asked.columns = number,
            (_, _, Some(name)) => asked.layout = Some(name),
            _ => break,
        }
        asked.steps = more;
    }
    asked
}

/// The rows of a prompt, with their colors.
fn take(theme: &str, settings: &str, prompt: &str) -> io::Result<Vec<String>> {
    let Asked {
        columns,
        layout,
        clean,
        root,
        ssh,
        work,
        steps,
    } = asked(prompt);
    let steps: Vec<&str> = steps.split(";;").map(str::trim).collect();
    let (typed, before) = steps.split_last().unwrap_or((&"", &[]));

    let layout = layout.map_or(String::new(), |name| format!("layout = \"{name}\"\n"));
    let mut home = home(theme, &format!("{layout}{settings}"))?;
    let inside = ["unshare", "-rn", "--uts", "--mount", "sh", "-c", INSIDE];
    home.inside = inside.iter().chain(&["sh"]).map(|s| (*s).into()).collect();
    if clean {
        home.set("LAB_CLEAN", "1");
    }
    if root {
        home.set("LAB_ROOT", "1");
    }
    if ssh {
        home.set("LAB_HOST", "web01");
        home.set("SSH_CONNECTION", "10.10.14.7 50000 10.10.11.42 22");
    }
    let mut shell = Shell::sized(&home, 24, columns)?;
    let first: &[&str] = match (clean, work) {
        (_, true) => WORK,
        (false, _) => &[TARGET],
        _ => &[],
    };
    for command in first.iter().chain(before) {
        shell.type_text(command);
        shell.enter();
    }
    // Git and the like come a little later.
    shell.quiet(Duration::from_millis(250));
    shell.type_text(typed);
    shell.quiet(Duration::from_millis(120));

    let screen = shell.screen();
    let plain: Vec<String> = screen.rows(0, columns).collect();
    let empty = |row: &String| row.trim().is_empty();
    // The living prompt: from the last empty row over the cursor, and what is
    // under it.
    let cursor = usize::from(screen.cursor_position().0);
    let first = plain[..=cursor].iter().rposition(empty);
    let last = plain.iter().rposition(|row| !empty(row));
    let last = last.map_or(0, |at| at + 1);
    let rows = screen.rows_formatted(0, columns).take(last);
    Ok(rows
        .skip(first.map_or(0, |at| at + 1))
        .map(|row| String::from_utf8_lossy(&row).into_owned())
        .collect())
}

fn look(theme: &str) -> Look {
    let (name, own) = theme.split_once('#').unwrap_or((theme, ""));
    let mut look = if name.starts_with("light") {
        Look::LIGHT
    } else {
        Look::DARK
    };
    if name.ends_with("16") {
        look.palette = SIXTEEN;
    }
    if let Some((background, text)) = own.split_once('/') {
        look.background = u32::from_str_radix(background, 16).unwrap_or(look.background);
        look.text = u32::from_str_radix(text, 16).unwrap_or(look.text);
    }
    look
}

fn main() -> io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let usage = || io::Error::other("looks FILE.png THEME SETTINGS ITEM... [-- ...]");
    let (file, rest) = args.split_first().ok_or_else(usage)?;
    let columns: Vec<&[String]> = rest.split(|a| a == "--").collect();
    if columns.iter().any(|c| c.len() < 3) {
        return Err(usage());
    }
    let items: Vec<(usize, usize)> = columns
        .iter()
        .enumerate()
        .flat_map(|(c, column)| (2..column.len()).map(move |i| (c, i)))
        .collect();
    let next = AtomicUsize::new(0);
    let done: Mutex<Vec<Vec<Vec<String>>>> =
        Mutex::new(columns.iter().map(|c| vec![Vec::new(); c.len()]).collect());
    let failed: Mutex<Option<io::Error>> = Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| {
                while let Some((c, i)) = items.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let [theme, settings, ..] = columns[*c] else {
                        continue;
                    };
                    let item = columns[*c][*i].as_str();
                    let rows = if let Some(title) = item.strip_prefix('=') {
                        Ok(vec![format!("\x1b[0;38;2;128;136;156m{title}")])
                    } else if let Some(path) = item.strip_prefix('@') {
                        std::fs::read_to_string(path)
                            .map(|text| text.lines().map(str::to_owned).collect())
                    } else {
                        take(theme, settings, item)
                    };
                    match rows {
                        Ok(rows) => {
                            if let Ok(mut done) = done.lock() {
                                done[*c][*i] = rows;
                            }
                        }
                        Err(error) => {
                            if let Ok(mut failed) = failed.lock() {
                                *failed = Some(error);
                            }
                        }
                    }
                }
            });
        }
    });
    if let Some(error) = failed.into_inner().ok().flatten() {
        return Err(error);
    }
    let done = done.into_inner().unwrap_or_default();

    // What is beside is at the same height.
    let most = done.iter().map(Vec::len).max().unwrap_or(0);
    let tall: Vec<usize> = (0..most)
        .map(|i| done.iter().filter_map(|c| c.get(i)).map(Vec::len).max())
        .map(|height| height.unwrap_or(0))
        .collect();
    let mut screens = Vec::new();
    for (column, args) in done.iter().zip(&columns) {
        let mut text = String::from("\x1b[?25l");
        let mut lines = 0;
        for (i, rows) in column.iter().enumerate().skip(2) {
            for row in 0..tall[i] {
                text.push_str(rows.get(row).map_or("", String::as_str));
                text.push_str("\x1b[0m\r\n");
                lines += 1;
            }
            if !args[i].starts_with('=') {
                text.push_str("\r\n");
                lines += 1;
            }
        }
        let prompts = args[2..].iter().filter(|a| !a.starts_with(['=', '@']));
        let widest = prompts.map(|a| asked(a).columns).max().unwrap_or(80);
        let mut parser = vt100::Parser::new(lines, widest, 0);
        parser.process(text.trim_end().as_bytes());
        screens.push((parser.screen().clone(), look(&args[0])));
    }
    let scenes: Vec<Scene<'_>> = screens
        .iter()
        .map(|(screen, look)| Scene {
            screen,
            look: *look,
        })
        .collect();
    Picture::new(22.0)?.beside(&scenes, Path::new(file))
}
