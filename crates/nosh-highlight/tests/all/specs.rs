//! What the spec of each tool says of its words.

use crate::check;

#[test]
fn flags_that_exist_and_that_do_not() {
    check(&[
        (
            "nmap -sCV --opne 10.0.0.1",
            "command(nmap) option(-sCV) option.unknown(--opne) ip(10.0.0.1)",
        ),
        // Not while it is being typed, wherever the cursor is in it.
        (
            "nmap --opne|> 10.0.0.1",
            "command(nmap) option(--opne) ip(10.0.0.1)",
        ),
        (
            "nmap --op|>ne 10.0.0.1",
            "command(nmap) option(--opne) ip(10.0.0.1)",
        ),
        // A short form that the tool takes is right.
        ("sqlmap --batc", "command(sqlmap) option(--batc)"),
        // A tool nobody has read, a tool without a spec, another machine's.
        ("hydra --nope", "command(hydra) option(--nope)"),
        ("cat --nope", "command(cat) option(--nope)"),
        (
            "ssh h nmap --opne",
            "command(ssh) domain(h) command(nmap) option(--opne)",
        ),
        // The alias is that tool; a function of its name may be anything.
        ("scan --opne", "command.alias(scan) option.unknown(--opne)"),
        (
            "nmap() { true }; nmap --opne",
            "function(nmap) separator(()) reserved({) command.builtin(true) reserved(}) separator(;) command.function(nmap) option(--opne)",
        ),
        // It may be in the variable.
        (
            "nmap --$NOPE 1.1.1.1",
            "command(nmap) option(--) var.unset($NOPE) ip(1.1.1.1)",
        ),
    ]);
}

#[test]
fn values_by_their_kind() {
    check(&[
        (
            "nmap -p22,80 -oN out.txt -iL users.txt",
            "command(nmap) option(-p) port(22) port.sign(,) port(80) option(-oN) path.new(out.txt) option(-iL) path(users.txt)",
        ),
        (
            "nmap -iL nope.txt x",
            "command(nmap) option(-iL) path.missing(nope.txt) domain(x)",
        ),
        (
            "nmap -iL nope.txt|> x",
            "command(nmap) option(-iL) path.partial(nope.txt) domain(x)",
        ),
        (
            "ffuf -w /usr/share/wordlists/nope.txt -u http://t.htb",
            "command(ffuf) option(-w) path.missing(/usr/share/wordlists/nope.txt) option(-u) url.scheme(http://) domain(t.htb)",
        ),
        // The word that stands for each line of the list is a hole too.
        (
            "ffuf -w users.txt:USER -u http://t.htb/USER",
            "command(ffuf) option(-w) path.wordlist(users.txt) url.sign(:) placeholder(USER) option(-u) url.scheme(http://) domain(t.htb) url.path(/) placeholder(USER)",
        ),
        (
            "curl -u bob:pw -d @notes -F f=@notes t.htb",
            "command(curl) option(-u) user(bob) secret(:pw) option(-d) url.sign(@) path(notes) option(-F) key(f) assign.sign(=) url.sign(@) path(notes) domain(t.htb)",
        ),
        (
            "hashcat -m 1000 31d6cfe0d16ae931b73c59d7e0c089c0",
            "command(hashcat) option(-m) number(1000) hash.nt(31d6cfe0d16ae931b73c59d7e0c089c0)",
        ),
        (
            "hashcat -m0 31d6cfe0d16ae931b73c59d7e0c089c0",
            "command(hashcat) option(-m) number(0) hash.md5(31d6cfe0d16ae931b73c59d7e0c089c0)",
        ),
        (
            "frida -U -f com.app -l notes",
            "command(frida) option(-U) option(-f) package(com.app) option(-l) path(notes)",
        ),
    ]);
}

#[test]
fn choices_that_are_not_one() {
    check(&[
        (
            "nmap -T9 x",
            "command(nmap) option(-T) value.unknown(9) domain(x)",
        ),
        ("nmap -T4 x", "command(nmap) option(-T) number(4) domain(x)"),
        ("nmap -T9|>", "command(nmap) option(-T) number(9)"),
        (
            "sqlmap --level 9 --risk=3",
            "command(sqlmap) option(--level) value.unknown(9) option(--risk) assign.sign(=) number(3)",
        ),
        (
            "nuclei -severity high,critical",
            "command(nuclei) option(-severity)",
        ),
        (
            "nuclei -severity high,criticla -silent",
            "command(nuclei) option(-severity) value.unknown(high,criticla) option(-silent)",
        ),
    ]);
}

#[test]
fn sub_commands() {
    check(&[
        (
            "gobuster dir -u http://t.htb",
            "command(gobuster) subcommand(dir) option(-u) url.scheme(http://) domain(t.htb)",
        ),
        (
            "gobuster dri x",
            "command(gobuster) subcommand.unknown(dri)",
        ),
        ("gobuster dri|>", "command(gobuster)"),
        (
            "nxc smb t.htb",
            "command(nxc) subcommand(smb) domain(t.htb)",
        ),
        // The alias had the sub-command.
        ("smb t.htb", "command.alias(smb) domain(t.htb)"),
    ]);
}

#[test]
fn a_value_that_never_came() {
    check(&[
        ("nmap -p", "command(nmap) option.unfinished(-p)"),
        ("nmap -p|>", "command(nmap) option(-p)"),
        ("nmap -p |>", "command(nmap) option(-p)"),
        (
            "nmap -p; echo|>",
            "command(nmap) option.unfinished(-p) separator(;) command.builtin(echo)",
        ),
        ("nmap -sV", "command(nmap) option(-sV)"),
        ("nmap -p $NOPE", "command(nmap) option(-p) var.unset($NOPE)"),
    ]);
}
