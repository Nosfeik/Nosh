//! How long a Tab takes: `nosh-lab tab [--quick]`.
//!
//! - **answer**: from asking the daemon to having its answer in zsh.
//! - **completer**: all that nosh does, with the answer handed to zsh.
//! - **Tab**: everything between the key and the last thing on the screen, with
//!   what zsh's own completion system does before and after.

use crate::bench::Times;
use crate::{Home, Shell};
use std::io;
use std::time::{Duration, Instant};

const ZSHRC: &str = r#"PS1='> '
NOSH_LANG=es TARGET=10.10.10.5
autoload -U compinit && compinit -u
source $NOSH_LAB_PLUGIN
typeset -ga _tab_answer _tab_whole
functions -c _nosh_call _tab_call
_nosh_call() {
  local -F now=$EPOCHREALTIME
  _tab_call "$@"
  local result=$?
  [[ $2 == complete ]] && _tab_answer+=( $(( (EPOCHREALTIME - now) * 1e6 )) )
  return result
}
functions -c _nosh _tab_nosh
_nosh() {
  local -F now=$EPOCHREALTIME
  _tab_nosh
  local result=$?
  _tab_whole+=( $(( (EPOCHREALTIME - now) * 1e6 )) )
  return result
}
_tab_tell() {
  print -l "$_tab_answer" "$_tab_whole" > ~/tab
  _tab_answer=() _tab_whole=()
}
zle -N _tab_tell
bindkey '^X^P' _tab_tell
"#;

const LINES: &[(&str, &str)] = &[
    ("one flag", "nmap --min-ra"),
    ("the flags of nmap", "nmap -"),
    ("the 273 of curl", "curl -"),
    ("sub-commands", "gobuster "),
    ("values of a flag", "curl -X P"),
    ("hosts and variables", "nmap "),
    ("wordlists", "ffuf -w "),
    ("786 modes of hashcat", "hashcat -m "),
    ("a mode by its name", "hashcat -m kerbe"),
    ("634 scripts of nmap", "nmap --script="),
];

pub fn run(quick: bool) -> io::Result<()> {
    let times = if quick { 15 } else { 100 };
    let home = Home::empty()?;
    home.write(".zshrc", ZSHRC)?;
    // compinit moves its dump to its place with it.
    home.real(&["mv"])?;
    for name in ["raft-medium-directories.txt", "common.txt", "big.txt"] {
        home.write(&format!("SecLists/Discovery/Web-Content/{name}"), "x\n")?;
    }
    let mut shell = Shell::sized(&home, 50, 160)?;
    println!("Milliseconds. {times} times each.\n");
    println!(
        "|  | answer: p50 | p95 | worst | completer: p50 | p95 | worst | Tab: p50 | p95 | worst |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|");
    for (name, line) in LINES {
        // The first one loads zsh's own functions, and unpacks the spec.
        press(&mut shell, line);
        tell(&mut shell, &home)?;
        let seen = Times::new((0..times).map(|_| press(&mut shell, line)).collect());
        let [answer, whole] = tell(&mut shell, &home)?;
        println!(
            "| {name} | {} | {} | {} |",
            answer.cells(),
            whole.cells(),
            seen.cells()
        );
    }
    let status = home.nosh(&["status"])?;
    for line in status.lines().filter(|l| l.starts_with("memory")) {
        println!("\nThe daemon after all that: {line} KiB");
    }
    Ok(())
}

/// Writes the line, presses Tab, and gives the microseconds until the last
/// thing zsh writes.
fn press(shell: &mut Shell, line: &str) -> f64 {
    shell.send(b"\x15");
    shell.settle();
    shell.send(line.as_bytes());
    shell.settle();
    let start = Instant::now();
    shell.send(b"\t");
    let mut last = start;
    while shell.read(Duration::from_millis(if last == start { 500 } else { 25 })) {
        last = Instant::now();
    }
    // Out of the menu, if there is one.
    shell.send(b"\x07");
    shell.settle();
    (last - start).as_secs_f64() * 1e6
}

fn tell(shell: &mut Shell, home: &Home) -> io::Result<[Times; 2]> {
    shell.send(b"\x15\x18\x10");
    shell.settle();
    let text = std::fs::read_to_string(home.path().join("tab"))?;
    let mut lists = text.lines().map(|line| {
        let numbers = line.split(' ').filter_map(|n| n.parse().ok());
        Times::new(numbers.collect())
    });
    let mut next = || lists.next().unwrap_or_default();
    Ok([next(), next()])
}
