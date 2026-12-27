//! Lines inside a line, and what one command does to the next.

use crate::check;

#[test]
fn a_shell_and_its_line() {
    check(&[
        (
            "sh -c 'nmpa 10.0.0.1 | cat'",
            "command.unknown(sh) option(-c) string.quote(') command.unknown(nmpa) ip(10.0.0.1) separator(|) command(cat) string.quote(')",
        ),
        // What this shell expands stays, and what the other one does too.
        (
            "/bin/sh -c \"cat $TARGET \\$HOME \\\"a b\\\"\"",
            "command(/bin/sh) option(-c) string.quote(\") command(cat) var.target($TARGET) var(\\$HOME) string.quote(\\\") path.missing(a b) string.quote(\\\"\")",
        ),
        // It has no aliases and no functions.
        (
            "/bin/sh -c 'll; y; echo'",
            "command(/bin/sh) option(-c) string.quote(') command.unknown(ll) separator(;) command.unknown(y) separator(;) command.builtin(echo) string.quote(')",
        ),
        (
            "bash -lc 'id'",
            "command.unknown(bash) option(-lc) string.quote(') command.unknown(id) string.quote(')",
        ),
        // Half written, inside too.
        (
            "/bin/sh -c 'nma|>'",
            "command(/bin/sh) option(-c) string.quote(') command.partial(nma) string.quote(')",
        ),
        (
            "/bin/sh -c 'nma|>",
            "command(/bin/sh) option(-c) string.unclosed(') command.partial(nma)",
        ),
        (
            "alias x='nmpa -x' ll='ls'",
            "command.builtin(alias) assign(x) assign.sign(=) string.quote(') command.unknown(nmpa) option(-x) string.quote(') assign(ll) assign.sign(=) string.quote(') command.unknown(ls) string.quote(')",
        ),
        // A script is not a line.
        (
            "/bin/sh notes -c 'nmpa'",
            "command(/bin/sh) path(notes) option(-c) string.quote(') command.unknown(nmpa) string.quote(')",
        ),
    ]);
}

#[test]
fn another_machine() {
    check(&[
        (
            "ssh bob@h 'nmpa /no/such; ll'",
            "command(ssh) user(bob) user.sign(@) domain(h) string.quote(') command(nmpa) separator(;) command(ll) string.quote(')",
        ),
        (
            "ssh -p 22 bob@h sudo nmpa 10.0.0.1",
            "command(ssh) option(-p) port(22) user(bob) user.sign(@) domain(h) prefix(sudo) command(nmpa) ip(10.0.0.1)",
        ),
        (
            "adb shell pm list",
            "command(adb) subcommand(shell) subcommand(pm) subcommand(list)",
        ),
        (
            "adb shell cat /no/such -x",
            "command(adb) subcommand(shell) command(cat) option(-x)",
        ),
    ]);
}

#[test]
fn commands_among_the_arguments() {
    check(&[
        (
            "env find . -exec grep x {} \\; -print",
            "prefix(env) command.unknown(find) path(.) option(-exec) command(grep) placeholder({}) separator(\\;) option(-print)",
        ),
        (
            "sshpass -p pw ssh bob@h",
            "command(sshpass) option(-p) secret(pw) command(ssh) user(bob) user.sign(@) domain(h)",
        ),
        (
            "watch 'cat notes | jq'",
            "command.unknown(watch) string.quote(') command(cat) path(notes) separator(|) command(jq) string.quote(')",
        ),
        (
            "sudo ll; sudo fdisk; sudo echo",
            "prefix(sudo) command.unknown(ll) separator(;) prefix(sudo) command(fdisk) separator(;) prefix(sudo) command(echo)",
        ),
        (
            "noglob ll; command ll; nocorrect ll; builtin cd; exec y",
            "prefix(noglob) command.unknown(ll) separator(;) prefix(command) command.unknown(ll) separator(;) prefix(nocorrect) command.alias(ll) separator(;) prefix(builtin) command.builtin(cd) separator(;) prefix(exec) command.function(y)",
        ),
    ]);
}

#[test]
fn here_documents() {
    check(&[
        (
            "cat <<EOF\na $TARGET\nEOF",
            "command(cat) redirect(<<) heredoc.tag(EOF) separator(\n) heredoc(a ) var.target($TARGET) heredoc(\n) heredoc.tag(EOF)",
        ),
        (
            "cat <<'EOF'\na $TARGET\nEOF",
            "command(cat) redirect(<<) heredoc.tag('EOF') separator(\n) heredoc(a $TARGET\n) heredoc.tag(EOF)",
        ),
        (
            "/bin/sh <<EOF\nnmpa $TARGET\nEOF",
            "command(/bin/sh) redirect(<<) heredoc.tag(EOF) separator(\n) command.unknown(nmpa) var.target($TARGET) separator(\n) heredoc.tag(EOF)",
        ),
    ]);
}

#[test]
fn what_came_before_counts() {
    check(&[
        // The folder changed.
        (
            "cd /etc && cat hosts",
            "command.builtin(cd) path(/etc) separator(&&) command(cat) path(hosts)",
        ),
        (
            "cd /etc && cat notes",
            "command.builtin(cd) path(/etc) separator(&&) command(cat) path.missing(notes)",
        ),
        (
            "(cd /etc); cat notes",
            "separator(() command.builtin(cd) path(/etc) separator();) command(cat) path(notes)",
        ),
        // Nobody knows where it is now.
        (
            "cd $PASS; cat nope; ./nope",
            "command.builtin(cd) var.secret($PASS) separator(;) command(cat) separator(;) command(./nope)",
        ),
        // Somebody may have left it there.
        (
            "curl -o a.sh t.htb && cat a.sh && ./a.sh",
            "command(curl) option(-o) path.new(a.sh) domain(t.htb) separator(&&) command(cat) separator(&&) command.partial(./a.sh)",
        ),
        // The line asks first whether it is there.
        (
            "[[ -f nope ]] && cat nope; [ -f nope ] && cat nope",
            "reserved([[) reserved(-f) reserved(]]) separator(&&) command(cat) separator(;) command.unknown([) option(-f) separator(&&) command(cat)",
        ),
        (
            "python3 -m http.server 80; python3 nope.py",
            "command(python3) option(-m) number(80) separator(;) command(python3)",
        ),
        (
            "python3 nope.py; cat =ls x(.)",
            "command(python3) path.missing(nope.py) separator(;) command(cat) glob(() glob())",
        ),
        // Reading leaves nothing.
        (
            "cat notes; cat nope",
            "command(cat) path(notes) separator(;) command(cat) path.missing(nope)",
        ),
        (
            "f() { cat }; f; nmpa",
            "function(f) separator(()) reserved({) command(cat) reserved(}) separator(;) command.function(f) separator(;) command.unknown(nmpa)",
        ),
        (
            "PATH=/x:$PATH; nmpa",
            "assign(PATH) assign.sign(=) url.sign(:) var($PATH) separator(;) command.partial(nmpa)",
        ),
    ]);
}
