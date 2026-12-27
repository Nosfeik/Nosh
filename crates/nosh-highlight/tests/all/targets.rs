//! What a pentester looks for in a line.

use crate::{check, check_values};

#[test]
fn addresses() {
    check_values(&[
        ("10.10.10.5", "ip(10.10.10.5)"),
        ("10.10.10.0/24", "ip(10.10.10.0) ip.mask(/24)"),
        ("10.10.10.1-254", "ip(10.10.10.1-254)"),
        ("10.10.*.1", "ip(10.10.*.1)"),
        (
            "10.10.10.1-10.10.10.9",
            "ip(10.10.10.1) url.sign(-) ip(10.10.10.9)",
        ),
        ("10.10.10.256", "ip.bad(10.10.10.256)"),
        ("10.10.10.5:8080", "ip(10.10.10.5) port.sign(:) port(8080)"),
        (
            "10.10.10.5:99999",
            "ip(10.10.10.5) port.sign(:) port.bad(99999)",
        ),
        ("10.0.0.1,10.0.0.2", "ip(10.0.0.1) url.sign(,) ip(10.0.0.2)"),
        ("::1", "ip.mine(::1)"),
        ("10.10.14.7:4444", "ip.mine(10.10.14.7) port.mine(:4444)"),
        (
            "/dev/tcp/10.10.14.7/4444",
            "url.scheme(/dev/tcp/) ip.mine(10.10.14.7) url.sign(/) port.mine(4444)",
        ),
        ("10.10.10.256|>", "ip(10.10.10.256)"),
        ("fe80::1%tun0", "ip(fe80::1%tun0)"),
        ("2001:db8::/32", "ip(2001:db8::) ip.mask(/32)"),
        (
            "'[::1]:80'",
            "string.quote(') ip.mine([::1]) port.mine(:80) string.quote(')",
        ),
        ("1.2.3", ""),
        ("v1.2.3.4", ""),
        ("12:30", ""),
        ("aa:bb:cc:dd:ee:ff", "mac(aa:bb:cc:dd:ee:ff)"),
        ("10.10.10.$PASS", "ip(10.10.10.) var.secret($PASS)"),
        ("$TARGET:80", "var.target($TARGET)"),
    ]);
}

#[test]
fn names() {
    check_values(&[
        ("target.htb", "domain(target.htb)"),
        (
            "www.example.com:443",
            "domain(www.example.com) port.sign(:) port(443)",
        ),
        ("dc01.corp.local", "domain(dc01.corp.local)"),
        ("foo.com", "path(foo.com)"),
        ("scan.xml", ""),
        ("poc.py", ""),
        ("www.nic.sh", "domain(www.nic.sh)"),
        ("a.b.c", ""),
        ("e.g.", ""),
        (
            "admin@corp.local",
            "user(admin) user.sign(@) domain(corp.local)",
        ),
        (
            "root@10.10.10.5:/tmp",
            "user(root) user.sign(@) ip(10.10.10.5) url.sign(:) url.path(/tmp)",
        ),
    ]);
    check(&[
        (
            "ssh root@dc01",
            "command(ssh) user(root) user.sign(@) domain(dc01)",
        ),
        ("nmap localhost", "command(nmap) domain(localhost)"),
        (
            "nmap $TARGET dc01",
            "command(nmap) var.target($TARGET) domain(dc01)",
        ),
    ]);
}

#[test]
fn urls() {
    check_values(&[
        (
            "https://api.target.htb:8443/v1/login",
            "url.scheme(https://) domain(api.target.htb) port.sign(:) port(8443) url.path(/v1/login)",
        ),
        (
            "'http://10.10.10.5/a?id=1&token=x#top'",
            "string.quote(') url.scheme(http://) ip(10.10.10.5) url.path(/a) url.sign(?) url.key(id) url.sign(=) url.value(1) url.sign(&) url.key(token) url.sign(=) secret(x) url.fragment(#top) string.quote(')",
        ),
        (
            "ftp://bob:hunter2@h/",
            "url.scheme(ftp://) user(bob) secret(:hunter2) user.sign(@) domain(h) url.path(/)",
        ),
        (
            "\"http://$TARGET/x\"",
            "string.quote(\") url.scheme(http://) var.target($TARGET) url.path(/x) string.quote(\")",
        ),
        ("http://", "url.scheme(http://)"),
        (
            "//10.10.10.5/c$",
            "url.sign(//) ip(10.10.10.5) url.path(/c$)",
        ),
        (
            "http://[::1]:80/",
            "url.scheme(http://) ip.mine([::1]) port.mine(:80) url.path(/)",
        ),
    ]);
    check(&[
        (
            "ffuf -u http://t.htb/FUZZ -w rockyou.txt",
            "command(ffuf) option(-u) url.scheme(http://) domain(t.htb) url.path(/) placeholder(FUZZ) option(-w) path.wordlist(rockyou.txt)",
        ),
        ("curl t.htb/x", "command(curl) domain(t.htb) url.path(/x)"),
        (
            "curl -H 'Host: FUZZ.t.htb' -H \"Authorization: Bearer $PASS\"",
            "command(curl) option(-H) string.quote(') header(Host) url.sign(:) string( ) placeholder(FUZZ) domain(.t.htb) string.quote(') option(-H) string.quote(\") header(Authorization) url.sign(:) string( ) header(Bearer ) var.secret($PASS) string.quote(\")",
        ),
    ]);
}

#[test]
fn hashes() {
    let nt = "31d6cfe0d16ae931b73c59d7e0c089c0";
    let lm = "aad3b435b51404eeaad3b435b51404ee";
    let sha1 = "da39a3ee5e6b4b0d3255bfef95601890afd80709";
    let sha256 = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    let cases = [
        (nt.to_owned(), format!("hash.md5({nt})")),
        (format!("{lm}:{nt}"), format!("hash.lm.empty({lm}:) hash.nt({nt})")),
        (format!(":{nt}"), format!("hash.lm(:) hash.nt({nt})")),
        (sha1.to_owned(), format!("hash.sha1({sha1})")),
        (sha256.to_owned(), format!("hash.sha256({sha256})")),
        (
            "'$2b$12$abcdefghijklmnopqrstuv'".to_owned(),
            "string.quote(') hash.type($2b$12$) hash.bcrypt(abcdefghijklmnopqrstuv) string.quote(')".to_owned(),
        ),
        (
            "'$krb5asrep$23$bob@CORP:ab$cd'".to_owned(),
            "string.quote(') hash.type($krb5asrep$23$) user(bob) hash.krb5asrep(@) domain(CORP) hash.krb5asrep(:ab$cd) string.quote(')".to_owned(),
        ),
        (
            "'$krb5tgs$23$*svc$CORP$x*$ab$cd'".to_owned(),
            "string.quote(') hash.type($krb5tgs$23$) hash.krb5tgs(*) user(svc) hash.krb5tgs($) domain(CORP) hash.krb5tgs($x*$ab$cd) string.quote(')".to_owned(),
        ),
        (
            format!("Administrator:500:{lm}:{nt}:::"),
            format!("user(Administrator) number(500) hash.lm.empty({lm}:) hash.nt({nt})"),
        ),
        (
            format!("bob::CORP:1122334455667788:{nt}:0101"),
            format!("user(bob) domain(CORP) hash.netntlm(1122334455667788:{nt}:0101)"),
        ),
        ("deadbeef".to_owned(), String::new()),
    ];
    let cases: Vec<(&str, &str)> = cases
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    check_values(&cases);
    check(&[(
        &format!("nxc smb 10.10.10.5 -u bob -H {nt}"),
        &format!(
            "command(nxc) subcommand(smb) ip(10.10.10.5) option(-u) user(bob) option(-H) hash.nt({nt})"
        ),
    )]);
}

#[test]
fn credentials() {
    check(&[
        (
            "nxc smb 10.10.10.5 -u bob -p 'P@ss w0rd!' --shares",
            "command(nxc) subcommand(smb) ip(10.10.10.5) option(-u) user(bob) option(-p) secret('P@ss w0rd!') option(--shares)",
        ),
        (
            "nxc smb 10.10.10.5 -u users.txt -p $PASS",
            "command(nxc) subcommand(smb) ip(10.10.10.5) option(-u) path.wordlist(users.txt) option(-p) var.secret($PASS)",
        ),
        (
            "smbclient //10.10.10.5/s -U 'corp\\bob%pw'",
            "command(smbclient) url.sign(//) ip(10.10.10.5) url.path(/s) option(-U) string.quote(') domain(corp) user.sign(\\) user(bob) secret(%pw) string.quote(')",
        ),
        (
            "impacket-secretsdump 'corp.local/bob:p@ss@10.10.10.5'",
            "command(impacket-secretsdump) string.quote(') domain(corp.local) user.sign(/) user(bob) secret(:p@ss) user.sign(@) ip(10.10.10.5) string.quote(')",
        ),
        (
            "curl -H 'X-Token: abc' http://h/",
            "command(curl) option(-H) string.quote(') header(X-Token) url.sign(:) string( ) secret(abc) string.quote(') url.scheme(http://) domain(h) url.path(/)",
        ),
        (
            "cat eyJhbGciOi.eyJzdWIi.abc",
            "command(cat) secret(eyJhbGciOi.eyJzdWIi.abc)",
        ),
        (
            "hydra -l admin -P rockyou.txt 10.10.10.5 http-post '/l:u=^USER^'",
            "command(hydra) option(-l) user(admin) option(-P) path.wordlist(rockyou.txt) ip(10.10.10.5) string.quote(') url.path(/l) url.sign(:) url.key(u) url.sign(=) placeholder(^USER^) string.quote(')",
        ),
    ]);
}
