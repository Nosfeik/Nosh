//! The variables of the session, the target of now, and the engagement.

use crate::{check, painted};

#[test]
fn whose_a_variable_is() {
    check(&[
        (
            "echo $TARGET $DOMAIN $RHOST $LHOST $PASSWORD $FOO",
            "command.builtin(echo) var.target($TARGET) var.target($DOMAIN) var.target($RHOST) var.mine($LHOST) var.secret($PASSWORD) var($FOO)",
        ),
        (
            "export LHOST=tun0 LPORT=443 TARGET=t.htb PASS=x URL=http://t.htb WL=notes",
            "command.builtin(export) assign(LHOST) assign.sign(=) interface(tun0) assign(LPORT) assign.sign(=) port.mine(443) assign(TARGET) assign.sign(=) domain(t.htb) assign(PASS) assign.sign(=) secret(x) assign(URL) assign.sign(=) url.scheme(http://) domain(t.htb) assign(WL) assign.sign(=) path(notes)",
        ),
        (
            "LHOST=1.2.3.4 PWD_FILE=notes",
            "assign(LHOST) assign.sign(=) ip.mine(1.2.3.4) assign(PWD_FILE) assign.sign(=) path(notes)",
        ),
    ]);
}

#[test]
fn a_variable_that_is_not_there() {
    check(&[
        ("echo $NOPE ", "command.builtin(echo) var.unset($NOPE)"),
        // Written for when it is not.
        (
            "echo ${NOPE:-x} ${NOPE-x} ${+NOPE} ${(P)NOPE}",
            "command.builtin(echo) var(${NOPE:-x}) var(${NOPE-x}) var(${+NOPE}) var(${(P)NOPE})",
        ),
        (
            "echo ${NOPE:=x} $NOPE",
            "command.builtin(echo) var(${NOPE:=x}) var($NOPE)",
        ),
        (
            "[[ -z $NOPE ]] && echo $NOPE ",
            "reserved([[) reserved(-z) var($NOPE) reserved(]]) separator(&&) command.builtin(echo) var.unset($NOPE)",
        ),
        // Something before gives it a value, or may.
        (
            "for NOPE in a; do echo $NOPE; done",
            "reserved(for) assign(NOPE) reserved(in) separator(;) reserved(do) command.builtin(echo) var($NOPE) separator(;) reserved(done)",
        ),
        (
            "read -r NOPE; echo $NOPE ",
            "command.builtin(read) option(-r) separator(;) command.builtin(echo) var($NOPE)",
        ),
        (
            "source notes; echo $NOPE ",
            "command.builtin(source) path(notes) separator(;) command.builtin(echo) var($NOPE)",
        ),
        (
            "y; echo $NOPE ",
            "command.function(y) separator(;) command.builtin(echo) var($NOPE)",
        ),
        // Of the other shell.
        (
            "/bin/sh -c 'echo $NOPE '",
            "command(/bin/sh) option(-c) string.quote(') command.builtin(echo) var($NOPE) string.quote(')",
        ),
    ]);
}

#[test]
fn the_target_written_by_hand() {
    check(&[
        (
            "nmap 10.10.11.42 10.10.11.43",
            "command(nmap) target(10.10.11.42) ip(10.10.11.43)",
        ),
        (
            "curl http://10.10.11.42:80/",
            "command(curl) url.scheme(http://) target(10.10.11.42) port.sign(:) port(80) url.path(/)",
        ),
        (
            "ssh bob@10.10.11.42",
            "command(ssh) user(bob) user.sign(@) target(10.10.11.42)",
        ),
        (
            "nmap 10.10.11.42/24",
            "command(nmap) target(10.10.11.42) ip.mask(/24)",
        ),
    ]);
    // It is asked for when there is something to compare with it, once.
    let (_, painted) = painted("nmap 10.0.0.1 10.0.0.2");
    assert!(
        painted.unknown_vars.is_empty(),
        "{:?}",
        painted.unknown_vars
    );
}

#[test]
fn out_of_the_engagement() {
    check(&[
        ("nmap 10.99.99.99", "command(nmap) outside(10.99.99.99)"),
        (
            "git clone http://10.99.99.99/x",
            "command.unknown(git) url.scheme(http://) ip(10.99.99.99) url.path(/x)",
        ),
    ]);
}
