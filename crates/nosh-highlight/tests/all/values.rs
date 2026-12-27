//! Values told by their shape alone.

use crate::{check, check_values};

#[test]
fn lists_of_hosts_and_ports() {
    check_values(&[
        (
            "10.0.0.1:22,80,8000-8100",
            "ip(10.0.0.1) port.sign(:) port(22) port.sign(,) port(80) port.sign(,) port(8000) port.sign(-) port(8100)",
        ),
        (
            "10.0.0.1:80,10.0.0.2:81",
            "ip(10.0.0.1) port.sign(:) port(80) url.sign(,) ip(10.0.0.2) port.sign(:) port(81)",
        ),
        (
            "8080:10.0.0.1:80",
            "port(8080) port.sign(:) ip(10.0.0.1) port.sign(:) port(80)",
        ),
        (
            "R:8080:127.0.0.1:80",
            "url.sign(R:) port(8080) port.sign(:) ip.mine(127.0.0.1) port.mine(:80)",
        ),
        ("12:30:45", ""),
        ("10.0.0.{1..254}", "ip(10.0.0.{1..254})"),
        ("10.0.0.{a..b}", "brace({) brace(..) brace(})"),
    ]);
    check(&[(
        "ssh -L 8080:127.0.0.1:80 -D 1080 bob@h",
        "command(ssh) option(-L) port.mine(8080:) ip(127.0.0.1) port.sign(:) port(80) option(-D) port.mine(1080) user(bob) user.sign(@) domain(h)",
    )]);
}

#[test]
fn shares_and_services() {
    check_values(&[
        (
            "'\\\\10.0.0.1\\c$'",
            "string.quote(') url.sign(\\\\) ip(10.0.0.1) url.path(\\c$) string.quote(')",
        ),
        (
            "'\\\\dc01\\share\\x'",
            "string.quote(') url.sign(\\\\) domain(dc01) url.path(\\share\\x) string.quote(')",
        ),
        ("//comentario", "path.new(//comentario)"),
        (
            "cifs/dc01.corp.local",
            "url.sign(/) domain(dc01.corp.local)",
        ),
        (
            "MSSQLSvc/sql.corp.local:1433",
            "url.sign(/) domain(sql.corp.local) port.sign(:) port(1433)",
        ),
        (
            "cn=admin,dc=corp,dc=local",
            "key(cn) assign.sign(=) url.value(admin) url.sign(,) key(dc) assign.sign(=) domain(corp) url.sign(,) key(dc) assign.sign(=) domain(local)",
        ),
        ("aabb.ccdd.eeff", "mac(aabb.ccdd.eeff)"),
        ("aa-bb-cc-dd-ee-ff", "mac(aa-bb-cc-dd-ee-ff)"),
    ]);
}

#[test]
fn numbers_dates_and_opaque_things() {
    check_values(&[
        ("5000", "number(5000)"),
        ("10s", "number(10) number.unit(s)"),
        ("1.5GB", "number(1.5) number.unit(GB)"),
        ("50%", "number(50) number.unit(%)"),
        ("3com", ""),
        ("2026-12-26", "date(2026-12-26)"),
        ("2026-13-26", ""),
        ("2026-12-26T10:00:00Z", "date(2026-12-26T10:00:00Z)"),
        (
            "550e8400-e29b-41d4-a716-446655440000",
            "uuid(550e8400-e29b-41d4-a716-446655440000)",
        ),
        ("0x41414141", "hex(0x41414141)"),
        (
            "'\\x90\\x90'",
            "string.quote(') hex(\\x90\\x90) string.quote(')",
        ),
        ("%41%42", "hex(%41%42)"),
        ("aGVsbG8gd29ybGQ=", "base64(aGVsbG8gd29ybGQ=)"),
        ("SuperLongClassNameOfJava", ""),
        ("deadbeef", ""),
    ]);
}

#[test]
fn tokens() {
    check_values(&[
        (
            concat!("ghp", "_abcdefghijklmnopqrstuvwxyz0123456789"),
            concat!("secret(ghp", "_abcdefghijklmnopqrstuvwxyz0123456789)"),
        ),
        (
            concat!("AKIA", "IOSFODNN7EXAMPLE"),
            concat!("secret(AKIA", "IOSFODNN7EXAMPLE)"),
        ),
        ("AKIA", ""),
        ("sk-lo-que-sea", ""),
        // Its first part is enough to know, while the rest is typed.
        ("eyJhbGciOiJIUzI1NiJ9|>", "secret(eyJhbGciOiJIUzI1NiJ9)"),
        ("eyJh", ""),
    ]);
}

#[test]
fn users_and_passwords_of_any_tool() {
    check(&[
        (
            "nxc smb h -u a b -p 'c d' e --shares",
            "command(nxc) subcommand(smb) domain(h) option(-u) user(a) user(b) option(-p) secret('c d') secret(e) option(--shares)",
        ),
        (
            "nope -u 'corp\\bob' -p pw --token x",
            "command.unknown(nope) option(-u) string.quote(') domain(corp) user.sign(\\) user(bob) string.quote(') option(-p) secret(pw) option(--token) secret(x)",
        ),
        (
            "nope -u http://t.htb -p 8080",
            "command.unknown(nope) option(-u) url.scheme(http://) domain(t.htb) option(-p) number(8080)",
        ),
        (
            "nope --password --user x",
            "command.unknown(nope) option(--password) option(--user) user(x)",
        ),
    ]);
}

#[test]
fn what_is_sent() {
    check(&[
        (
            "curl -d 'user=a&password=b' t.htb",
            "command(curl) option(-d) string.quote(') url.key(user) url.sign(=) url.value(a) url.sign(&) url.key(password) url.sign(=) secret(b) string.quote(') domain(t.htb)",
        ),
        (
            "curl -d '{\"a\": \"b\", \"token\": \"c\"}' t.htb",
            "command(curl) option(-d) string.quote(') string({) key(\"a\") string(: \"b\", ) key(\"token\") string(: ) secret(\"c\") string(}) string.quote(') domain(t.htb)",
        ),
        (
            "curl -b 'a=b; c=d' -H 'Cookie: e=f' t.htb",
            "command(curl) option(-b) string.quote(') url.key(a) url.sign(=) secret(b) url.sign(;) string( ) url.key(c) url.sign(=) secret(d) string.quote(') option(-H) string.quote(') header(Cookie) url.sign(:) string( ) url.key(e) url.sign(=) secret(f) string.quote(') domain(t.htb)",
        ),
        (
            "msfvenom LHOST=10.0.0.9 LPORT=1 x=",
            "command.unknown(msfvenom) key(LHOST) assign.sign(=) ip.mine(10.0.0.9) key(LPORT) assign.sign(=) port.mine(1) key(x) assign.sign(=)",
        ),
    ]);
}

#[test]
fn inside_a_longer_text() {
    check_values(&[
        (
            "'10.0.0.1 a.htb # x'",
            "string.quote(') ip(10.0.0.1) string( ) domain(a.htb) string( # x) string.quote(')",
        ),
        (
            "'connect((\"10.0.0.1\",80))'",
            "string.quote(') string(connect((\") ip(10.0.0.1) string(\",80))) string.quote(')",
        ),
        // Code is full of dots.
        (
            "'os.system(\"id\"); a.com.b(1)'",
            "string.quote(') string(os.system(\"id\"); a.com.b(1)) string.quote(')",
        ),
        (
            "'mira http://t.htb/a?b=1, y ya'",
            "string.quote(') string(mira ) url.scheme(http://) domain(t.htb) url.path(/a) url.sign(?) url.key(b) url.sign(=) url.value(1) string(, y ya) string.quote(')",
        ),
    ]);
}

#[test]
fn names_that_are_not_hosts() {
    check_values(&[
        ("main.go", ""),
        ("Makefile.am", ""),
        ("main.tf", ""),
        ("user.email", ""),
        ("com.example.app", "package(com.example.app)"),
        ("io.target.htb", "domain(io.target.htb)"),
        (
            "git@github.com:a/b.git",
            "user(git) user.sign(@) domain(github.com) url.sign(:) url.path(a/b.git)",
        ),
    ]);
}

#[test]
fn hashes_and_what_goes_with_them() {
    let md5 = "d41d8cd98f00b204e9800998ecf8427e";
    let cases = [
        (format!("{md5}:hola"), format!("hash.md5({md5}) secret(:hola)")),
        (format!("bob:{md5}"), format!("user(bob) user.sign(:) hash.md5({md5})")),
        (
            "'$office$*2013*100000*256*16*aaaabbbbccccdddd'".to_owned(),
            "string.quote(') hash.type($office$) hash.office(*2013*100000*256*16*aaaabbbbccccdddd) string.quote(')".to_owned(),
        ),
        (
            "'$vaya$1*1000*0123456789abcdef0123456789abcdef'".to_owned(),
            "string.quote(') hash.type($vaya$) hash.other(1*1000*0123456789abcdef0123456789abcdef) string.quote(')".to_owned(),
        ),
        ("'$foo$bar'".to_owned(), "string.quote(') string($foo$bar) string.quote(')".to_owned()),
    ];
    let cases: Vec<(&str, &str)> = cases
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    check_values(&cases);
}

#[test]
fn tools_with_a_way_of_their_own() {
    check(&[
        (
            "dig axfr @10.0.0.1 corp.local",
            "command(dig) url.sign(@) ip(10.0.0.1) domain(corp.local)",
        ),
        (
            "xfreerdp3 /v:10.0.0.1 /u:bob /p:pw +clipboard",
            "command(xfreerdp3) option(/v) assign.sign(:) ip(10.0.0.1) option(/u) assign.sign(:) user(bob) option(/p) assign.sign(:) secret(pw)",
        ),
        (
            "socat TCP-LISTEN:4444,fork TCP:10.0.0.1:80",
            "command(socat) url.scheme(TCP-LISTEN:) port(4444) option(,fork) url.scheme(TCP:) ip(10.0.0.1) port.sign(:) port(80)",
        ),
        (
            "sqlmap -u 'http://t.htb/?id=1*'",
            "command(sqlmap) option(-u) string.quote(') url.scheme(http://) domain(t.htb) url.path(/) url.sign(?) url.key(id) url.sign(=) url.value(1) placeholder(*) string.quote(')",
        ),
    ]);
}
