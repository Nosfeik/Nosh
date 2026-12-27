//! What the shell itself gives meaning to.

use crate::{check, painted};

#[test]
fn commands_that_exist_and_that_do_not() {
    check(&[
        ("nmap", "command(nmap)"),
        ("ll", "command.alias(ll)"),
        ("echo", "command.builtin(echo)"),
        ("y", "command.function(y)"),
        ("nmpa x", "command.unknown(nmpa)"),
        ("nma|>", "command.partial(nma)"),
        ("nma|> x", "command.partial(nma)"),
        ("nma x|>", "command.unknown(nma)"),
        ("nm|>pa", "command.partial(nmpa)"),
        ("./run.sh", "command(./run.sh)"),
        ("$PASS x", "var.secret($PASS)"),
        ("sudo nmap", "prefix(sudo) command(nmap)"),
        ("doas nmap", "command.unknown(doas) command(nmap)"),
        ("time nmap", "prefix(time) command(nmap)"),
        (
            "sudo -u root nmap",
            "prefix(sudo) option(-u) prefix.value(root) command(nmap)",
        ),
        (
            "cat notes G notes",
            "command(cat) path(notes) command.alias(G) path(notes)",
        ),
    ]);
}

#[test]
fn signs_and_words_of_the_shell() {
    check(&[
        (
            "cat | nmpa && jq; ll &",
            "command(cat) separator(|) command.unknown(nmpa) separator(&&) command(jq) separator(;) command.alias(ll) separator(&)",
        ),
        (
            "if cat; then ll; fi",
            "reserved(if) command(cat) separator(;) reserved(then) command.alias(ll) separator(;) reserved(fi)",
        ),
        (
            "for i in a; do ll $i; done",
            "reserved(for) assign(i) reserved(in) separator(;) reserved(do) command.alias(ll) var($i) separator(;) reserved(done)",
        ),
        ("cat # hi", "command(cat) comment(# hi)"),
        ("cat )", "command(cat) stray())"),
        (
            "cat 2>&1 >/dev/null",
            "command(cat) redirect(2>&1) redirect(>) path(/dev/null)",
        ),
        (
            "cat > out.txt",
            "command(cat) redirect(>) path.new(out.txt)",
        ),
        (
            "cat < nothere",
            "command(cat) redirect(<) path.missing(nothere)",
        ),
        ("cat < notes", "command(cat) redirect(<) path(notes)"),
        (
            "[[ -f notes ]]",
            "reserved([[) reserved(-f) path(notes) reserved(]])",
        ),
        (
            "f() { ll }",
            "function(f) separator(()) reserved({) command.alias(ll) reserved(})",
        ),
    ]);
}

#[test]
fn quotes_and_expansions() {
    check(&[
        (
            "cat 'a b'",
            "command(cat) string.quote(') path.missing(a b) string.quote(')",
        ),
        (
            "cat 'a b",
            "command(cat) string.unclosed(') path.partial(a b)",
        ),
        (
            "cat \"a $PASS\\\"\"",
            "command(cat) string.quote(\") string(a ) var.secret($PASS) escape(\\\") string.quote(\")",
        ),
        ("echo a\\ b", "command.builtin(echo) escape(\\ )"),
        (
            "cat $NOPE notes",
            "command(cat) var.unset($NOPE) path(notes)",
        ),
        ("cat $NOPE|>", "command(cat) var($NOPE)"),
        ("cat $TARGET", "command(cat) var.target($TARGET)"),
        (
            "NOPE=1; cat $NOPE",
            "assign(NOPE) assign.sign(=) number(1) separator(;) command(cat) var($NOPE)",
        ),
        (
            "cat $(nmpa 10.10.10.5)",
            "command(cat) subst($() command.unknown(nmpa) ip(10.10.10.5) subst())",
        ),
        ("cat *.txt", "command(cat) glob(*)"),
        ("cat !!", "command(cat) history(!!)"),
        ("cat $((1+2))", "command(cat) arith($((1+2)))"),
        ("cat ~/x", "command(cat) path.missing(~/x)"),
        ("tee ~/x", "command(tee) path.new(~/x)"),
        ("cat ~", "command(cat) path(~)"),
        (
            "export LHOST=10.10.14.7; cat $LHOST",
            "command.builtin(export) assign(LHOST) assign.sign(=) ip.mine(10.10.14.7) separator(;) command(cat) var.mine($LHOST)",
        ),
        (
            "TARGET=10.10.10.5",
            "assign(TARGET) assign.sign(=) ip(10.10.10.5)",
        ),
        (
            "export API_TOKEN=abc",
            "command.builtin(export) assign(API_TOKEN) assign.sign(=) secret(abc)",
        ),
    ]);
}

#[test]
fn options() {
    check(&[
        (
            "cat -A --number",
            "command(cat) option(-A) option(--number)",
        ),
        ("cat -- -A", "command(cat) option(--) path.missing(-A)"),
        ("cat -", "command(cat)"),
        (
            "nmap -p80,443 -p- -p 99999",
            "command(nmap) option(-p) port(80) port.sign(,) port(443) option(-p) port(-) option(-p) port.bad(99999)",
        ),
        (
            "john --wordlist=rockyou.txt hashes.txt",
            "command(john) option(--wordlist) assign.sign(=) path.wordlist(rockyou.txt) path(hashes.txt)",
        ),
        (
            "hashcat -m 1000 hashes.txt",
            "command(hashcat) option(-m) number(1000) path(hashes.txt)",
        ),
    ]);
}

#[test]
fn paths() {
    check(&[
        ("cat notes", "command(cat) path(notes)"),
        ("cat /etc/hosts", "command(cat) path(/etc/hosts)"),
        (
            "cat /etc/ho x|>",
            "command(cat) path.missing(/etc/ho) path.partial(x)",
        ),
        (
            "cat /no/such/file",
            "command(cat) path.missing(/no/such/file)",
        ),
        (
            "ssh x cat /no/such/file",
            "command(ssh) domain(x) command(cat)",
        ),
        (
            "cat $WL/rockyou.txt",
            "command(cat) var($WL) path.folder(/) path(rockyou.txt)",
        ),
        (
            "cat 'notes'",
            "command(cat) string.quote(') path(notes) string.quote(')",
        ),
        (
            "ffuf -w $WL/nope",
            "command(ffuf) option(-w) var($WL) path.missing(/nope)",
        ),
        ("cat plain", "command(cat) path.missing(plain)"),
        ("echo plain", "command.builtin(echo)"),
    ]);
}

#[test]
fn the_shell_is_asked_for_what_is_not_known() {
    let (_, painted) = painted("cat $WHO ${WHO} $OTHER $TARGET $1 $? $HOME");
    assert_eq!(painted.unknown_vars, ["WHO", "OTHER", "HOME"]);
}
