//! What is inside a word, what it cooks to, and where the cursor is.

use crate::show::{parts, read};
use nosh_line::cursor::{self, Quote};
use nosh_line::{HOLE, Item, Role};

fn check(cases: &[(&str, &str)]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(line, want)| {
            let got = parts(line);
            (got != *want).then(|| format!("{line:?}\n  want {want}\n   got {got}"))
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn quotes_and_escapes() {
    check(&[
        ("a'b c'd", "a·sq('b c')·d"),
        ("'a\\'", "sq('a\\')"),
        ("'a", "sq?('a)"),
        ("a\\ b", "a·esc(\\ )·b"),
        ("a\\", "a·esc(\\)"),
        ("\"a b\"", "dq[a b]"),
        ("\"a\\\"b\\n\"", "dq[a·esc(\\\")·b\\n]"),
        ("\"a", "dq?[a]"),
        ("$'a\\'b'", "dq$($'a\\'b')"),
        ("a\\ñb", "a·esc(\\ñ)·b"),
    ]);
}

#[test]
fn expansions() {
    check(&[
        ("$a", "var(a)"),
        ("$a.b", "var(a)·.b"),
        ("x$a[1]y", "x·var(a)·y"),
        ("${a}", "var(a)"),
        ("${a", "var?(a)"),
        ("${a:-$b}", "var(a var(b))"),
        ("${(s:,:)a}", "var(a)"),
        ("${#a}", "var(a)"),
        ("${a:-\"x y\"}", "var(a dq[x y])"),
        ("$1$10$?$$", "var(1)·var(10)·var(?)·var($)"),
        ("$", "$"),
        ("a$", "a$"),
        ("\"$a and ${b}\"", "dq[var(a)· and ·var(b)]"),
        ("$(a b)", "sub<cmd:a arg:b>"),
        ("$(a", "sub?<cmd:a>"),
        ("$(a \"$(b)\")c", "sub<cmd:a arg:\"$(b)\">·c"),
        ("\"$(a \"b c\")\"", "dq[sub<cmd:a arg:\"b c\">]"),
        ("`a b`", "sub<cmd:a arg:b>"),
        ("`a", "sub?<cmd:a>"),
        ("<(a)", "sub<cmd:a>"),
        ("$((1 + $a))", "math(var(a))"),
        ("$((1 + 2)", "math?()"),
        ("$((a) | b)", "sub<(:( cmd:a ):) pipe:| cmd:b>"),
        ("$[1+2]", "math()"),
        ("'$a'", "sq('$a')"),
        ("\\$a", "esc(\\$)·a"),
    ]);
}

#[test]
fn globs_braces_tildes_history() {
    check(&[
        ("*.txt", "glob(*)·.txt"),
        ("a?[a-z]b", "a·glob(?)·glob([a-z])·b"),
        ("a[b", "a[b"),
        ("~/x", "tilde(~)·/x"),
        ("~root/x", "tilde(~root)·/x"),
        ("a~b", "a~b"),
        ("A=~/x", "A=·tilde(~)·/x"),
        ("a{b,c}d", "a·brace({)·b·brace(,)·c·brace(})·d"),
        ("x{1..9}", "x·brace({)·1·brace(..)·9·brace(})"),
        ("a{b}c", "a{b}c"),
        ("!!", "hist(!!)"),
        ("!$", "hist(!$)"),
        ("!nmap:0", "hist(!nmap:0)"),
        ("a!", "a!"),
        ("'a!b'", "sq('a!b')"),
    ]);
}

#[test]
fn cooked_text_and_the_way_back() {
    let line = "x 'a b'\"c$d\"\\ e";
    let script = read(line);
    let word = script.items[1].word().unwrap();
    let cooked = word.cook(line);
    assert_eq!(cooked.text, format!("a bc{HOLE} e"));
    assert!(cooked.has_holes());
    let at = |text: &str| {
        let start = cooked.text.find(text).unwrap();
        cooked.source(start, start + text.len()).of(line)
    };
    assert_eq!(at("a b"), "a b");
    assert_eq!(at("c"), "c");
    assert_eq!(at(&HOLE.to_string()), "$d");
    assert_eq!(at(" e"), "\\ e");
    // Across a quote, the quote belongs to the piece.
    assert_eq!(at("bc"), "b'\"c");
}

#[test]
fn cooked_dollar_quotes() {
    let line = r"$'a\tb\x41\'c'";
    let script = read(line);
    let cooked = script.items[0].word().unwrap().cook(line);
    assert_eq!(cooked.text, "a\tbA'c");
    assert_eq!(cooked.source(3, 4).of(line), r"\x41");
}

/// `|` marks the cursor.
fn at(marked: &str) -> (String, Option<String>, Role, usize, String, Quote) {
    let cursor = marked.find('|').unwrap();
    let line = marked.replacen('|', "", 1);
    let script = read(&line);
    let at = cursor::at(&script, &line, cursor);
    let name = at
        .command
        .and_then(|c| c.name)
        .map(|n| at.script.items[n].span.of(&line).to_owned());
    (
        at.word
            .map(|w: &Item| w.span.of(&line).to_owned())
            .unwrap_or_default(),
        name,
        at.role,
        at.index,
        at.before,
        at.quote,
    )
}

#[test]
fn the_cursor_knows_where_it_is() {
    let nmap = || Some("nmap".to_owned());
    let s = str::to_owned;
    for (line, want) in [
        (
            "nm|",
            (
                s("nm"),
                Some(s("nm")),
                Role::Command,
                0,
                s("nm"),
                Quote::None,
            ),
        ),
        ("nmap |", (s(""), nmap(), Role::Arg, 0, s(""), Quote::None)),
        (
            "nmap -s|V x",
            (s("-sV"), nmap(), Role::Arg, 0, s("-s"), Quote::None),
        ),
        (
            "nmap -sV x|",
            (s("x"), nmap(), Role::Arg, 1, s("x"), Quote::None),
        ),
        (
            "nmap -sV |x",
            (s("x"), nmap(), Role::Arg, 1, s(""), Quote::None),
        ),
        (
            "nmap -iL '/usr/sh|",
            (
                s("'/usr/sh"),
                nmap(),
                Role::Arg,
                1,
                s("/usr/sh"),
                Quote::Single,
            ),
        ),
        ("a | |", (s(""), None, Role::Command, 0, s(""), Quote::None)),
        (
            "a; nmap |",
            (s(""), nmap(), Role::Arg, 0, s(""), Quote::None),
        ),
        (
            "sudo |",
            (s(""), None, Role::Command, 0, s(""), Quote::None),
        ),
        (
            "sudo nmap -|",
            (s("-"), nmap(), Role::Arg, 0, s("-"), Quote::None),
        ),
        (
            "nmap > |",
            (s(""), nmap(), Role::RedirectTarget, 0, s(""), Quote::None),
        ),
        (
            "echo $(nmap -p |",
            (s(""), nmap(), Role::Arg, 1, s(""), Quote::None),
        ),
        (
            "echo \"$(nmap -p| x)\"",
            (s("-p"), nmap(), Role::Arg, 0, s("-p"), Quote::None),
        ),
        (
            "echo $(nmap x)|",
            (
                s("$(nmap x)"),
                Some(s("echo")),
                Role::Arg,
                0,
                HOLE.to_string(),
                Quote::None,
            ),
        ),
        ("|", (s(""), None, Role::Command, 0, s(""), Quote::None)),
    ] {
        // The first `|` is the cursor unless the line has a pipe before it.
        let line = line.replacen("a | |", "a \u{1} |", 1);
        let got = at_with_pipe(&line);
        assert_eq!(got, want, "{line:?}");
    }
}

fn at_with_pipe(marked: &str) -> (String, Option<String>, Role, usize, String, Quote) {
    if marked.contains('\u{1}') {
        let line = "a | ";
        let script = read(line);
        let at = cursor::at(&script, line, line.len());
        return (
            String::new(),
            at.command.and_then(|c| c.name).map(|_| "?".to_owned()),
            at.role,
            at.index,
            at.before,
            at.quote,
        );
    }
    at(marked)
}
