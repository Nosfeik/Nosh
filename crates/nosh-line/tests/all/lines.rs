//! Lines in, roles out.

use crate::show::{read, read_with, roles, show};
use std::collections::HashMap;

/// Runs each line and shows every difference at once.
fn check(cases: &[(&str, &str)]) {
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(line, want)| {
            let got = roles(line);
            (got != *want).then(|| format!("{line:?}\n  want {want}\n   got {got}"))
        })
        .collect();
    assert!(wrong.is_empty(), "\n{}", wrong.join("\n"));
}

#[test]
fn plain_commands() {
    check(&[
        ("", ""),
        ("   ", ""),
        ("nmap", "cmd:nmap"),
        ("nmap -sV 10.10.10.5", "cmd:nmap arg:-sV arg:10.10.10.5"),
        ("  nmap\t-p- x ", "cmd:nmap arg:-p- arg:x"),
        ("echo a#b # c d", "cmd:echo arg:a#b #:# c d"),
        ("# all of it", "#:# all of it"),
        ("a \\\n b", "cmd:a arg:b"),
        ("a\nb", "cmd:a end:⏎ cmd:b"),
        ("echo 'ñandú' é", "cmd:echo arg:'ñandú' arg:é"),
    ]);
}

#[test]
fn pipes_and_lists() {
    check(&[
        ("a | b |& c", "cmd:a pipe:| cmd:b pipe:|& cmd:c"),
        ("a && b || c", "cmd:a op:&& cmd:b op:|| cmd:c"),
        (
            "a; b & c &! d &| e",
            "cmd:a end:; cmd:b bg:& cmd:c bg:&! cmd:d bg:&| cmd:e",
        ),
        ("a;b|c", "cmd:a end:; cmd:b pipe:| cmd:c"),
        ("| a", "stray:| cmd:a"),
        ("a ; ; b", "cmd:a end:; stray:; cmd:b"),
        ("a | | b", "cmd:a pipe:| stray:| cmd:b"),
        // An unquoted `&` in a URL cuts the command: better seen than run.
        (
            "curl http://x/?a=1&b=2",
            "cmd:curl arg:http://x/?a=1 bg:& set:b=2",
        ),
    ]);
}

#[test]
fn redirections() {
    check(&[
        ("a > f", "cmd:a r:> to:f"),
        ("a >f 2>&1", "cmd:a r:> to:f r:2>& to:1"),
        ("a 2>/dev/null | b", "cmd:a r:2> to:/dev/null pipe:| cmd:b"),
        ("a &> f", "cmd:a r:&> to:f"),
        ("a &>> f", "cmd:a r:&>> to:f"),
        ("a >> f < g", "cmd:a r:>> to:f r:< to:g"),
        ("> f a b", "r:> to:f cmd:a arg:b"),
        ("a <<< $x", "cmd:a r:<<< str:$x"),
        ("exec {fd}<>/dev/tcp", "pre:exec r:{fd}<> to:/dev/tcp"),
        ("a 5 > f", "cmd:a arg:5 r:> to:f"),
        ("a 80>f", "cmd:a arg:80 r:> to:f"),
        ("a <<(b)", "cmd:a r:< to:<(b)"),
        ("a x2>f", "cmd:a arg:x2 r:> to:f"),
        ("a >", "cmd:a r:>"),
        ("a > | b", "cmd:a r:> pipe:| cmd:b"),
        ("a >| f", "cmd:a r:>| to:f"),
        ("cat <(a b) =(c)", "cmd:cat arg:<(a b) arg:=(c)"),
        ("tee >(gzip > x.gz)", "cmd:tee arg:>(gzip > x.gz)"),
    ]);
}

#[test]
fn here_documents() {
    check(&[
        ("a <<EOF", "cmd:a r:<< tag:EOF"),
        (
            "a <<EOF\nx $y\nEOF\nb",
            "cmd:a r:<< tag:EOF end:⏎ doc:x $y⏎EOF end:⏎ cmd:b",
        ),
        (
            "a <<'EOF' | b\nx\nEOF",
            "cmd:a r:<< tag:'EOF' pipe:| cmd:b end:⏎ doc:x⏎EOF",
        ),
        ("a <<-E\n\tx\n\tE", "cmd:a r:<<- tag:E end:⏎ doc:\tx⏎\tE"),
        ("a <<E\nx\n", "cmd:a r:<< tag:E end:⏎ doc?:x⏎"),
    ]);
}

#[test]
fn assignments() {
    check(&[
        ("A=b", "set:A=b"),
        ("A=b c D=e", "set:A=b cmd:c arg:D=e"),
        ("A+=b B[1]=c cmd", "set:A+=b set:B[1]=c cmd:cmd"),
        ("x=(1 2 3) y", "set:x= (:( el:1 el:2 el:3 ):) cmd:y"),
        ("x=(a\nb)", "set:x= (:( el:a end:⏎ el:b ):)"),
        ("export A=b C", "cmd:export set:A=b arg:C"),
        (
            "local x=(1 2) y=3",
            "cmd:local set:x= (:( el:1 el:2 ):) set:y=3",
        ),
        ("alias s=sudo", "cmd:alias set:s=sudo"),
        ("1A=b", "cmd:1A=b"),
        ("a=$(id -u) b", "set:a=$(id -u) cmd:b"),
        ("TARGET=10.10.10.5", "set:TARGET=10.10.10.5"),
    ]);
}

#[test]
fn commands_that_run_commands() {
    check(&[
        ("sudo nmap -sS x", "pre:sudo cmd:nmap arg:-sS arg:x"),
        (
            "sudo -u root -E nmap",
            "pre:sudo parg:-u parg:root parg:-E cmd:nmap",
        ),
        ("sudo -- -x", "pre:sudo parg:-- cmd:-x"),
        ("sudo A=b nmap", "pre:sudo set:A=b cmd:nmap"),
        (
            "env -i -u HOME A=b nmap A=b",
            "pre:env parg:-i parg:-u parg:HOME set:A=b cmd:nmap arg:A=b",
        ),
        ("time nmap", "pre:time cmd:nmap"),
        ("time ( a; b )", "pre:time (:( cmd:a end:; cmd:b ):)"),
        ("timeout 10s nmap", "pre:timeout parg:10s cmd:nmap"),
        (
            "timeout -k 5 10s nmap -v",
            "pre:timeout parg:-k parg:5 parg:10s cmd:nmap arg:-v",
        ),
        (
            "sudo proxychains4 -q nmap",
            "pre:sudo pre:proxychains4 parg:-q cmd:nmap",
        ),
        (
            "a | xargs -n1 -I {} b {}",
            "cmd:a pipe:| pre:xargs parg:-n1 parg:-I parg:{} cmd:b arg:{}",
        ),
        ("sudo", "pre:sudo"),
        ("sudo -u", "pre:sudo parg:-u"),
        ("command -v nmap", "pre:command parg:-v cmd:nmap"),
        ("'sudo' id", "pre:'sudo' cmd:id"),
        ("nmap sudo", "cmd:nmap arg:sudo"),
    ]);
}

#[test]
fn aliases_of_prefixes() {
    let aliases: HashMap<String, String> = [
        ("s", "sudo -E"),
        ("root", "sudo -u root"),
        ("up", "sudo pacman -Syu"),
        ("sudo", "sudo "),
    ]
    .map(|(k, v)| (k.to_owned(), v.to_owned()))
    .into();
    for (line, want) in [
        ("s nmap x", "pre:s cmd:nmap arg:x"),
        ("root nmap", "pre:root cmd:nmap"),
        ("up nmap", "cmd:up arg:nmap"),
        ("sudo nmap", "pre:sudo cmd:nmap"),
    ] {
        assert_eq!(show(line, &read_with(line, &aliases)), want, "{line}");
    }
}

#[test]
fn groups_and_functions() {
    check(&[
        ("(a; b) | c", "(:( cmd:a end:; cmd:b ):) pipe:| cmd:c"),
        ("{ a; }", "kw:{ cmd:a end:; kw:}"),
        ("{a; }", "kw:{ cmd:a end:; kw:}"),
        ("{ echo a }", "kw:{ cmd:echo arg:a kw:}"),
        ("f() { a }", "fn:f (:( ):) kw:{ cmd:a kw:}"),
        ("f () a", "fn:f (:( ):) cmd:a"),
        (
            "function f g { a; }",
            "kw:function fn:f fn:g kw:{ cmd:a end:; kw:}",
        ),
        (
            "function f() { a; }",
            "kw:function fn:f (:( ):) kw:{ cmd:a end:; kw:}",
        ),
        ("a )", "cmd:a stray:)"),
        ("a; }", "cmd:a end:; stray:}"),
        ("a ;; b", "cmd:a stray:;; cmd:b"),
        ("(( x = 1 + 2 ))", "math:(( x = 1 + 2 ))"),
        ("(( x", "math?:(( x"),
        ("((a) | b)", "(:( (:( cmd:a ):) pipe:| cmd:b ):)"),
        ("ls (a|b) *(.)", "cmd:ls arg:(a|b) arg:*(.)"),
        ("echo } a", "cmd:echo arg:} arg:a"),
    ]);
}

#[test]
fn control_flow() {
    check(&[
        (
            "if a; then b; elif c; then d; else e; fi",
            "kw:if cmd:a end:; kw:then cmd:b end:; kw:elif cmd:c end:; kw:then cmd:d end:; kw:else cmd:e end:; kw:fi",
        ),
        (
            "for i in a b; do c $i; done",
            "kw:for var:i kw:in each:a each:b end:; kw:do cmd:c arg:$i end:; kw:done",
        ),
        ("for i (a b) c", "kw:for var:i (:( each:a each:b ):) cmd:c"),
        (
            "for ((i=0;i<3;i++)) do a; done",
            "kw:for math:((i=0;i<3;i++)) kw:do cmd:a end:; kw:done",
        ),
        (
            "while read l; do a; done < f",
            "kw:while cmd:read arg:l end:; kw:do cmd:a end:; kw:done r:< to:f",
        ),
        (
            "case $x in a|b) c;; (d) e;; *) f; esac",
            "kw:case case:$x kw:in pat:a pipe:| pat:b ):) cmd:c cend:;; (:( pat:d ):) cmd:e cend:;; pat:* ):) cmd:f end:; kw:esac",
        ),
        ("repeat 3 a b", "kw:repeat n:3 cmd:a arg:b"),
        ("! a", "kw:! cmd:a"),
        (
            "[[ -f x && $a == (b|c) ]] && d",
            "kw:[[ if:-f if:x op:&& if:$a if:== if:(b|c) kw:]] op:&& cmd:d",
        ),
        ("[[ ( a ) ]]", "kw:[[ (:( if:a ):) kw:]]"),
        ("[[ a < b ]]", "kw:[[ if:a if:< if:b kw:]]"),
        ("[ -f x ]", "cmd:[ arg:-f arg:x arg:]"),
        ("fi", "stray:fi"),
        ("echo if then", "cmd:echo arg:if arg:then"),
        ("'if' a", "cmd:'if' arg:a"),
    ]);
}

#[test]
fn what_is_still_open() {
    for line in [
        "a 'b",
        "a \"b",
        "a $(b",
        "a `b",
        "a ${b",
        "a $((1",
        "a |",
        "a &&",
        "(a",
        "{ a",
        "if a",
        "for i in a; do b",
        "case x in",
        "[[ a",
        "a <<E",
        "a <<E\nb",
        "a \\",
        "x=(1",
        "a >",
        "a \"$(b",
        "a <(b",
        "a |\n",
        "a $'b",
    ] {
        assert!(!read(line).closed, "{line:?} is not finished");
    }
    for line in [
        "a 'b'",
        "a \"b\"",
        "a $(b)",
        "(a)",
        "{ a }",
        "if a; then b; fi",
        "a <<E\nb\nE",
        "x=(1)",
        "a | b",
        "a &",
        "[[ a ]]",
        "a |\nb",
        "for i in a; do b; done",
    ] {
        assert!(read(line).closed, "{line:?} is finished");
    }
}

#[test]
fn simple_commands_are_gathered() {
    let line = "A=1 sudo -u root nmap -oN f x 2>/dev/null | tee log; (id) | wc";
    let script = read(line);
    let text = |i: usize| script.items[i].span.of(line);
    let nmap = &script.commands[0];
    assert_eq!(
        nmap.assigns.iter().map(|i| text(*i)).collect::<Vec<_>>(),
        ["A=1"]
    );
    assert_eq!(text(nmap.prefixes[0].word), "sudo");
    assert_eq!(
        nmap.prefixes[0]
            .args
            .iter()
            .map(|i| text(*i))
            .collect::<Vec<_>>(),
        ["-u", "root"]
    );
    assert_eq!(nmap.name.map(text), Some("nmap"));
    assert_eq!(
        nmap.args.iter().map(|i| text(*i)).collect::<Vec<_>>(),
        ["-oN", "f", "x"]
    );
    assert_eq!(
        nmap.redirects.iter().map(|i| text(*i)).collect::<Vec<_>>(),
        ["2>"]
    );
    assert_eq!(
        nmap.span.of(line),
        "A=1 sudo -u root nmap -oN f x 2>/dev/null"
    );
    assert!(nmap.piped_out && !nmap.piped_in);
    let names: Vec<_> = script.commands.iter().map(|c| c.name.map(text)).collect();
    assert_eq!(names, [Some("nmap"), Some("tee"), Some("id"), Some("wc")]);
    assert!(script.commands[1].piped_in && !script.commands[1].piped_out);
    assert!(script.commands[3].piped_in);
}
