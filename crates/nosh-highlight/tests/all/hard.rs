//! Lines that nobody would write: whatever comes, nothing panics, nothing
//! takes long, and the pieces stay in order inside the line.

use crate::{Fake, aliases};
use nosh_highlight::{Painted, paint};
use nosh_line::Options;
use nosh_spec::Specs;
use std::time::{Duration, Instant};

/// An unoptimized build under load is some thirty times slower than the one
/// that ships; this only has to tell a line from a square.
const MOST: Duration = Duration::from_millis(if cfg!(debug_assertions) { 1500 } else { 60 });

fn check(line: &str, cursor: usize) -> Painted {
    let started = Instant::now();
    let script = nosh_line::parse_with(line, Options::default(), &aliases());
    let painted = paint(line, cursor, &script, &Fake, &Specs);
    let took = started.elapsed();
    let start: String = line.chars().take(80).collect();
    assert!(took < MOST, "{took:?} for {} bytes: {start}", line.len());
    let mut last = 0;
    for region in &painted.regions {
        assert!(
            region.span.start >= last && region.span.end <= line.len(),
            "{start}"
        );
        assert!(
            line.get(region.span.start..region.span.end).is_some(),
            "cuts a letter: {start}"
        );
        last = region.span.end;
    }
    painted
}

/// xorshift: the same lines every time.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % sides.max(1) as u64) as usize
    }

    fn pick<'a>(&mut self, list: &[&'a str]) -> &'a str {
        list[self.roll(list.len())]
    }
}

const PIECES: &[&str] = &[
    " ",
    " ",
    " ",
    "'",
    "\"",
    "`",
    "$",
    "$(",
    ")",
    "(",
    "((",
    "))",
    "{",
    "}",
    "[",
    "]",
    "[[",
    "]]",
    "<",
    ">",
    "<<",
    "<<<",
    ">&",
    "|",
    "||",
    "&",
    "&&",
    ";",
    ";;",
    "\\",
    "\n",
    "\t",
    "#",
    "!",
    "!!",
    "~",
    "*",
    "?",
    "=",
    ":",
    "@",
    "/",
    "//",
    "://",
    "%",
    "-",
    "--",
    ",",
    ".",
    "..",
    "^",
    "+",
    "ñ",
    "🕸",
    "\u{FFFC}",
    "e\u{301}",
    "日本",
    "\0",
    "\u{1b}[31m",
    "a",
    "0",
    "10.10.10.5",
    "::1",
    "http://",
    "eyJhbGciOi",
    "$2b$",
    "$krb5tgs$23$",
    "aad3b435b51404eeaad3b435b51404ee",
    "FUZZ",
    "nmap",
    "-p",
    "sudo",
    "ssh",
    "sh -c '",
    "bash -c \"",
    "find -exec",
    "if",
    "then",
    "fi",
    "for",
    "in",
    "do",
    "done",
    "case",
    "esac",
    "EOF",
    "<<EOF\n",
    "curl -H 'Cookie: ",
    "{\"pass\":\"",
    "a=b&c=d",
    "user:pw@",
    "\\\\host\\",
    "${x:-",
    "$((",
    "${(",
    "x=(",
    "R:80:h:80",
    "/v:",
    "@",
    "cn=a,dc=",
    "TCP:",
    "0x",
    "%41",
    "\\x41",
];

#[test]
fn whatever_comes() {
    let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
    let corpus: Vec<&str> = include_str!("right.txt").lines().collect();
    let rounds = if cfg!(debug_assertions) {
        6_000
    } else {
        300_000
    };
    let begun = Instant::now();
    let mut bytes = 0;
    for _ in 0..rounds {
        let mut line = if dice.roll(3) == 0 {
            String::new()
        } else {
            dice.pick(&corpus).to_owned()
        };
        for _ in 0..1 + dice.roll(12) {
            let mut at = dice.roll(line.len() + 1);
            while !line.is_char_boundary(at) {
                at -= 1;
            }
            match dice.roll(16) {
                0 => line.truncate(at),
                1..4 => {
                    let mut end = (at + dice.roll(12)).min(line.len());
                    while !line.is_char_boundary(end) {
                        end += 1;
                    }
                    line.replace_range(at..end, "");
                }
                _ => line.insert_str(at, dice.pick(PIECES)),
            }
        }
        let cursor = if dice.roll(2) == 0 {
            usize::MAX
        } else {
            dice.roll(line.len() + 2)
        };
        bytes += line.len();
        check(&line, cursor);
    }
    let each = begun.elapsed() / rounds;
    println!("{rounds} lines, {bytes} bytes, {each:?} each");
    assert!(bytes / rounds as usize > 40, "too short to find anything");
}

#[test]
fn walls_of_the_same() {
    let long = if cfg!(debug_assertions) {
        4_000
    } else {
        20_000
    };
    for piece in PIECES {
        let line = piece.repeat(long / piece.len());
        check(&line, usize::MAX);
        check(&format!("nmap {line}"), line.len());
        check(&format!("echo '{line}"), usize::MAX);
        check(&format!("curl -d '{line}' http://t.htb"), usize::MAX);
        check(&format!("bash -c \"{line}\""), usize::MAX);
        check(&format!("{piece} {piece} ").repeat(long / 40), usize::MAX);
    }
}

#[test]
fn a_very_long_word() {
    let base64 = "QUJDRGVmZ2hpamtsbW5vcHFy0123".repeat(700);
    let painted = check(&format!("echo {base64} | base64 -d"), usize::MAX);
    assert!(painted.regions.len() < 10);
    check(&format!("powershell -enc {base64}=="), usize::MAX);
    check(
        &format!("hashcat '$krb5tgs$23${}'", "ab01".repeat(4000)),
        usize::MAX,
    );
    check(&"10.0.0.1,".repeat(2000), usize::MAX);
    check(&format!("nmap -p {}", "80,".repeat(5000)), usize::MAX);
}

/// The daemon gives each shell a small stack, and one that overflows takes
/// every shell's colors with it. An unoptimized build needs more.
#[test]
fn the_stack_of_the_daemon_is_enough() {
    let size = 512 * 1024 * if cfg!(debug_assertions) { 4 } else { 1 };
    let worst = [
        "$(".repeat(400),
        "`".repeat(401),
        "\"$(".repeat(300),
        "${x:-".repeat(400),
        "$((".repeat(400),
        "(".repeat(4000),
        "<(".repeat(400),
        "bash -c \"".repeat(200),
        "bash -c '$(bash -c \"$(bash -c ".repeat(100),
        "find . -exec ".repeat(400),
        "ssh h sudo sshpass -p x ".repeat(200),
        "eval \"alias x='bash -c \\\"".repeat(100),
        "python3 secretsdump.py ".repeat(300),
        "if ".repeat(2000),
        "{ ".repeat(2000),
    ];
    let thread = std::thread::Builder::new().stack_size(size).spawn(move || {
        for line in &worst {
            check(line, usize::MAX);
            check(&format!("bash -c \"$({line}"), line.len());
        }
    });
    assert!(thread.unwrap().join().is_ok());
}
