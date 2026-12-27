//! How long a key takes, seen from two places.
//!
//! - **From zsh**: the plugin's own functions are wrapped, and `EPOCHREALTIME`
//!   is read when a line is asked for, when its answer is taken, and when the
//!   colors are on the screen. Also what the hook holds each key for.
//! - **From the terminal**: the time from writing a key in the
//!   pseudo-terminal to the last thing zsh writes because of it. This is what
//!   is compared with a zsh without colors and with zsh-syntax-highlighting.

use crate::{Home, Shell};
use std::io;
use std::time::{Duration, Instant};

/// Times each step from inside the shell, for nosh only.
pub(crate) const PROBE: &str = r#"
typeset -ga _probe_answer _probe_shown _probe_hook
typeset -gF _probe_since=0
functions -c _nosh_hl_ask _probe_ask
_nosh_hl_ask() { _probe_since=$EPOCHREALTIME; _probe_ask "$@" }
functions -c _nosh_on_highlight _probe_on
_nosh_on_highlight() {
  local -F now=$EPOCHREALTIME since=$_probe_since
  _probe_on "$@"
  _probe_answer+=( $(( (now - since) * 1e6 )) )
  _probe_shown+=( $(( (EPOCHREALTIME - since) * 1e6 )) )
}
functions -c _nosh_hl_redraw _probe_redraw
_nosh_hl_redraw() {
  local -F now=$EPOCHREALTIME
  _probe_redraw "$@"
  _probe_hook+=( $(( (EPOCHREALTIME - now) * 1e6 )) )
}
_probe_tell() {
  print -l "answer $_probe_answer" "shown $_probe_shown" "hook $_probe_hook" > ~/probe
  _probe_answer=() _probe_shown=() _probe_hook=()
}
zle -N _probe_tell
bindkey '^X^P' _probe_tell
"#;

/// A line of a pentester, made as long as asked by saying more of the same.
pub(crate) fn line(length: usize) -> String {
    const PIECES: &[&str] = &[
        "nmap -p 22,80 ",
        "10.10.10.0/24 ",
        "-oA scan/full ",
        "| grep -v 'a b' ",
        "&& curl -s \"http://$TARGET:8080/a?b=c\" ",
        "-H 'X-A: 1' ",
        "/etc/hosts ",
        "; echo $(id -u) ",
    ];
    let mut line = String::new();
    for piece in PIECES.iter().cycle() {
        if line.len() + piece.len() > length {
            break;
        }
        line.push_str(piece);
    }
    let missing = length.saturating_sub(line.len());
    line + &"x".repeat(missing)
}

#[derive(Default, Clone)]
pub struct Times(Vec<f64>);

impl Times {
    pub fn new(microseconds: Vec<f64>) -> Self {
        Self(microseconds)
    }

    pub fn add(&mut self, time: Duration) {
        self.0.push(time.as_secs_f64() * 1e6);
    }

    /// A word, and microseconds after it.
    pub fn of(line: &str) -> Self {
        let numbers = line.split(' ').skip(1);
        Self(numbers.filter_map(|n| n.parse().ok()).collect())
    }

    /// Microseconds at a share (0 to 1) of the sorted list.
    fn at(&self, share: f64) -> f64 {
        let mut sorted = self.0.clone();
        sorted.sort_by(f64::total_cmp);
        let index = ((sorted.len() as f64 - 1.0) * share).round() as usize;
        sorted.get(index).copied().unwrap_or(f64::NAN)
    }

    pub fn join(&mut self, more: Self) {
        self.0.extend(more.0);
    }

    /// The same as [`Self::cells`], in millionths of a second.
    pub fn micro(&self) -> String {
        let [half, most, worst] = [0.5, 0.95, 1.0].map(|share| self.at(share));
        format!("{half:6.0} | {most:6.0} | {worst:6.0}")
    }

    /// Middle, 95 of 100 and worst, in milliseconds, for a table.
    pub fn cells(&self) -> String {
        format!(
            "{:6.2} | {:6.2} | {:6.2}",
            self.at(0.5) / 1000.0,
            self.at(0.95) / 1000.0,
            self.at(1.0) / 1000.0
        )
    }
}

/// Types `keys` keys at the end of `base` and times each one until zsh is
/// quiet again.
pub(crate) fn type_keys(shell: &mut Shell, base: &str, keys: usize) -> Times {
    shell.send(b"\x15");
    shell.settle();
    shell.paste(base);
    shell.quiet(Duration::from_millis(100));
    let mut times = Times::default();
    for key in "abcdefghij ".bytes().cycle().take(keys) {
        let start = Instant::now();
        shell.send(&[key]);
        let mut last = start;
        // The first byte can take long; after it, 6 ms of silence is the end.
        while shell.read(if last == start {
            Duration::from_millis(200)
        } else {
            Duration::from_millis(6)
        }) {
            last = Instant::now();
        }
        times.0.push((last - start).as_secs_f64() * 1e6);
        // Nobody types faster than this, and it lets the machine rest.
        std::thread::sleep(Duration::from_millis(8));
    }
    times
}

pub(crate) fn probe(shell: &mut Shell, home: &Home) -> io::Result<[Times; 3]> {
    let file = home.path().join("probe");
    let _ = std::fs::remove_file(&file);
    shell.send(b"\x18\x10");
    shell.settle();
    let text = std::fs::read_to_string(&file)?;
    let mut lists = text.lines().map(Times::of);
    let mut next = || lists.next().unwrap_or_default();
    Ok([next(), next(), next()])
}

pub(crate) const LENGTHS: [usize; 3] = [20, 200, 2000];

/// `lines`: only the three lengths of line, to compare two builds in turns.
pub fn run(quick: bool, lines: bool) -> io::Result<()> {
    let keys = if quick { 40 } else { 300 };
    println!("Milliseconds. {keys} keys each.\n");
    println!("| from zsh | line | p50 | p95 | worst |\n|---|---|---|---|---|");
    let home = with_nosh(PROBE)?;
    let mut shell = Shell::sized(&home, 50, 160)?;
    let mut typed = Vec::new();
    for length in LENGTHS {
        type_keys(&mut shell, &line(length), 5);
        probe(&mut shell, &home)?;
        let seen = type_keys(&mut shell, &line(length), keys);
        let [answer, shown, hook] = probe(&mut shell, &home)?;
        for (name, times) in [
            ("answer taken", &answer),
            ("colors shown", &shown),
            ("key held by the hook", &hook),
        ] {
            println!("| {name} | {length} | {} |", times.cells());
        }
        typed.push(seen);
    }
    if lines {
        return Ok(());
    }

    println!("\n| from the terminal | line | p50 | p95 | worst |\n|---|---|---|---|---|");
    let show = |name: &str, all: &[Times]| {
        for (length, times) in LENGTHS.iter().zip(all) {
            println!("| {name} | {length} | {} |", times.cells());
        }
    };
    show("nosh", &typed);
    drop(shell);
    drop(home);
    let others = [
        ("zsh alone", String::new()),
        (
            "zsh-syntax-highlighting",
            "zmodload zsh/zle; bindkey -e\nfor f in /usr/share/zsh/plugins /usr/share; do f+=/zsh-syntax-highlighting/zsh-syntax-highlighting.zsh; [[ -r $f ]] && source $f && break; done\n".to_owned(),
        ),
    ];
    for (name, extra) in others {
        let home = Home::empty()?;
        home.write(".zshrc", &format!("PS1='> '\n{extra}"))?;
        let mut shell = Shell::sized(&home, 50, 160)?;
        let all: Vec<Times> = LENGTHS
            .iter()
            .map(|length| type_keys(&mut shell, &line(*length), keys / 2))
            .collect();
        show(name, &all);
    }

    trouble(keys / 2)?;
    cold(if quick { 5 } else { 30 })?;
    rest(quick)
}

fn with_nosh(extra: &str) -> io::Result<Home> {
    let home = Home::plain()?;
    home.append(".zshrc", &format!("TARGET=10.10.10.5\n{extra}"))?;
    Ok(home)
}

/// Typing when the daemon does not answer, or is not there at all.
fn trouble(keys: usize) -> io::Result<()> {
    let home = with_nosh(PROBE)?;
    let mut shell = Shell::sized(&home, 50, 160)?;
    type_keys(&mut shell, &line(200), 5);
    if let Some(pid) = home.daemon() {
        crate::signal(pid, libc::SIGSTOP);
        let times = type_keys(&mut shell, &line(200), keys);
        println!("| nosh, daemon stopped | 200 | {} |", times.cells());
        crate::signal(pid, libc::SIGCONT);
    }
    drop(shell);
    let mut home = Home::plain()?;
    home.set("NOSH_BIN", "/bin/false");
    let mut shell = Shell::sized(&home, 50, 160)?;
    let times = type_keys(&mut shell, &line(200), keys);
    println!("| nosh, no daemon | 200 | {} |", times.cells());
    Ok(())
}

/// The first line of a shell when no daemon runs: from the key to its colors.
fn cold(rounds: usize) -> io::Result<()> {
    let home = with_nosh("")?;
    let mut held = Times::default();
    let mut colors = Times::default();
    let mut shell = Shell::sized(&home, 50, 160)?;
    for _ in 0..rounds {
        shell.send(b"\x15");
        shell.settle();
        shell.paste("nmap 10.10.10.");
        home.nosh(&["quit"])?;
        shell.quiet(Duration::from_millis(60));
        let start = Instant::now();
        shell.send(b"5");
        shell.until(2, |s| s.text().contains("10.10.10.5"));
        held.0.push(start.elapsed().as_secs_f64() * 1e6);
        let painted = |s: &Shell| s.look("10.10.10.5").is_some_and(|l| !l.fg.is_empty());
        shell.until(2, painted);
        colors.0.push(start.elapsed().as_secs_f64() * 1e6);
    }
    println!("| no daemon yet: the key | 15 | {} |", held.cells());
    println!("| no daemon yet: its colors | 15 | {} |", colors.cells());
    Ok(())
}

/// What the daemon costs while nobody types, and how long the plugin takes to
/// load.
fn rest(quick: bool) -> io::Result<()> {
    let home = with_nosh("")?;
    let mut shells = Vec::new();
    for _ in 0..5 {
        shells.push(Shell::sized(&home, 50, 160)?);
    }
    for shell in &mut shells {
        type_keys(shell, &line(2000), 10);
    }
    println!("\ndaemon, five shells, after long lines:");
    wait(&home, if quick { 3 } else { 30 });

    println!("  loading the plugin: {:.2} ms", load(&Home::empty()?)?);
    println!(
        "  loading the plugin in a home like yours: {:.2} ms",
        load(&Home::like_yours()?)?
    );
    Ok(())
}

/// The memory of a home's daemon, and the CPU it takes when nobody asks.
pub fn wait(home: &Home, seconds: u64) {
    let Some(pid) = home.daemon() else {
        return;
    };
    let ticks = || {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/schedstat")).unwrap_or_default();
        stat.split(' ')
            .next()
            .and_then(|t| t.parse::<u64>().ok())
            .unwrap_or(0)
    };
    let before = ticks();
    std::thread::sleep(Duration::from_secs(seconds));
    let used = (ticks() - before) as f64 / 1e6;
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
    let field = |name: &str| {
        status
            .lines()
            .find_map(|l| l.strip_prefix(name))
            .unwrap_or_default()
            .trim()
            .to_owned()
    };
    println!(
        "  memory {} (its own: {})",
        field("VmRSS:"),
        field("RssAnon:")
    );
    println!("  threads {}", field("Threads:"));
    println!("  {used:.3} ms of CPU in {seconds} s of rest");
}

/// What `source nosh.plugin.zsh` takes, after everything else in the home.
fn load(home: &Home) -> io::Result<f64> {
    let old = std::fs::read_to_string(home.path().join(".zshrc.local")).unwrap_or_default();
    home.write(
        ".zshrc.local",
        &format!(
            "{}zmodload zsh/datetime\nt=$EPOCHREALTIME\nsource $NOSH_LAB_PLUGIN\nprint $(( (EPOCHREALTIME - t) * 1000 )) > ~/took\n",
            old.replace("source $NOSH_LAB_PLUGIN\n", "")
        ),
    )?;
    if !home.path().join(".zshrc").exists() {
        home.write(".zshrc", "PS1='> '\nsource ~/.zshrc.local\n")?;
    }
    let mut times = Times::default();
    for _ in 0..10 {
        drop(Shell::sized(home, 50, 160)?);
        let took = std::fs::read_to_string(home.path().join("took"))?;
        times.0.push(took.trim().parse().unwrap_or(f64::NAN));
    }
    Ok(times.at(0.5))
}
