//! The words of a command in, what each of them is out.

use nosh_spec::{Known, Oracle, Reader, Seen, Specs, ValueKind, What, find, names};

/// `nmap -p 80 host` as `flag(-p) ports(80) arg:target(host)`.
fn read(line: &str) -> String {
    let mut words = line.split(' ');
    let tool = words.next().unwrap();
    let mut reader = Reader::new(find(tool).unwrap_or_else(|| panic!("no spec of {tool}")));
    let mut out = Vec::new();
    for word in words {
        out.push(match reader.word(word) {
            Seen::Command(command) => format!("command:{}({word})", command.name),
            Seen::Value(_, value) => format!("{}({word})", value.kind.name()),
            Seen::Arg(arg) => format!("arg:{}({word})", arg.value.kind.name()),
            Seen::End => "end(--)".to_owned(),
            Seen::Line => format!("line({word})"),
            Seen::NotACommand => format!("notacommand({word})"),
            Seen::Extra => format!("extra({word})"),
            Seen::Flags(pieces) => {
                assert_eq!(pieces[0].from, 0);
                assert_eq!(pieces.last().unwrap().to, word.len());
                assert!(pieces.windows(2).all(|p| p[0].to == p[1].from));
                pieces
                    .iter()
                    .map(|p| {
                        let text = &word[p.from..p.to];
                        match p.what {
                            What::Flag(_) => format!("flag({text})"),
                            What::Sign => "sign(=)".to_owned(),
                            What::Value(_, value) => format!("{}({text})", value.kind.name()),
                            What::Unknown => format!("unknown({text})"),
                            What::Maybe => format!("maybe({text})"),
                            What::Loose => format!("loose({text})"),
                        }
                    })
                    .collect::<Vec<_>>()
                    .join("+")
            }
        });
    }
    if let Some((flag, _)) = reader.owes() {
        out.push(format!("owes({})", flag.names[0]));
    }
    out.join(" ")
}

#[track_caller]
fn check(line: &str, expected: &str) {
    assert_eq!(read(line), expected, "{line}");
}

#[test]
fn nmap() {
    check(
        "nmap -p 80,443 -sCV 10.10.10.5",
        "flag(-p) ports(80,443) flag(-sC)+flag(V) arg:target(10.10.10.5)",
    );
    check("nmap -p80", "flag(-p)+ports(80)");
    check("nmap -p- -T4", "flag(-p)+ports(-) flag(-T)+enum(4)");
    check(
        "nmap -PS22,80 -vv",
        "flag(-PS)+ports(22,80) flag(-v)+flag(v)",
    );
    check("nmap --script=vuln", "flag(--script)+sign(=)+enum(vuln)");
    // Its help only writes it with `=`.
    check(
        "nmap --script vuln x",
        "flag(--script) enum(vuln) arg:target(x)",
    );
    check("nmap --min-rate", "flag(--min-rate) owes(--min-rate)");
    // A unique prefix of a long one, as getopt takes it.
    check("nmap --min-ra 50", "flag(--min-ra) int(50)");
    check("nmap --nope -sX -Pn", "unknown(--nope) flag(-sX) flag(-Pn)");
    check("nmap --nope=1", "unknown(--nope)+sign(=)+loose(1)");
    check("nmap a b c", "arg:target(a) arg:target(b) arg:target(c)");
    check("nmap -- -x", "end(--) arg:target(-x)");
    check("nmap -p\u{fffc}", "flag(-p)+ports(\u{fffc})");
}

#[test]
fn flags_of_go() {
    check(
        "ffuf -u http://x/FUZZ -w /a:FUZZ -mc=200",
        "flag(-u) url(http://x/FUZZ) flag(-w) wordlist(/a:FUZZ) flag(-mc)+sign(=)+status(200)",
    );
    check(
        "ffuf --u http://x -mcx",
        "flag(--u) url(http://x) unknown(-mcx)",
    );
    check("ffuf -c=true -s", "flag(-c)+sign(=)+maybe(true) flag(-s)");
}

#[test]
fn subcommands_and_their_flags() {
    check(
        "gobuster dir -u http://x -w /l --np",
        "command:dir(dir) flag(-u) url(http://x) flag(-w) wordlist(/l) flag(--np)",
    );
    check("gobuster dirr", "notacommand(dirr)");
    check(
        "gobuster dns -h --nope",
        "command:dns(dns) flag(-h) unknown(--nope)",
    );
    check(
        "apktool d x.apk -o out",
        "command:d(d) arg:apk(x.apk) flag(-o) outdir(out)",
    );
    check("apktool decode x.apk", "command:d(decode) arg:apk(x.apk)");
}

#[test]
fn another_command_line() {
    check(
        "adb shell pm list packages",
        "command:shell(shell) command:pm(pm) command:list(list) command:packages(packages)",
    );
    check(
        "adb shell ls -la /sdcard",
        "command:shell(shell) line(ls) line(-la) line(/sdcard)",
    );
}

#[test]
fn john_only_takes_an_equals_sign() {
    check(
        "john --wordlist=/r --format=NT hashes",
        "flag(--wordlist)+sign(=)+wordlist(/r) flag(--format)+sign(=)+enum(NT) arg:hashfile(hashes)",
    );
    check(
        "john --wordlist hashes",
        "flag(--wordlist) arg:hashfile(hashes)",
    );
}

#[test]
fn letters_together() {
    check(
        "curl -skL http://x",
        "flag(-s)+flag(k)+flag(L) arg:url(http://x)",
    );
    check(
        "curl -sXPOST -Hfoo:bar",
        "flag(-s)+flag(X)+method(POST) flag(-H)+header(foo:bar)",
    );
    check("curl -so out", "flag(-s)+flag(o) outfile(out)");
    check(
        "hashcat -m1000 h.txt",
        "flag(-m)+enum(1000) arg:hashfile(h.txt)",
    );
}

#[test]
fn argparse() {
    check(
        "secretsdump.py -just-dc-user krbtgt corp/admin@10.0.0.1",
        "flag(-just-dc-user) user(krbtgt) arg:target(corp/admin@10.0.0.1)",
    );
}

#[test]
fn a_repeated_flag_is_not_offered_again() {
    let mut reader = Reader::new(find("ffuf").unwrap());
    let offers = |reader: &Reader, name: &str| reader.flags().any(|f| f.is(name));
    assert!(offers(&reader, "-u") && offers(&reader, "-H"));
    for word in ["-u", "x", "-H", "a: b"] {
        reader.word(word);
    }
    assert!(!offers(&reader, "-u"));
    assert!(offers(&reader, "-H"));
    let mut reader = Reader::new(find("adb").unwrap());
    reader.word("-d");
    assert!(!offers(&reader, "-e"), "it clashes with -d");
}

#[test]
fn what_comes_next() {
    let mut reader = Reader::new(find("gobuster").unwrap());
    let next = reader.next();
    assert!(next.commands.iter().any(|c| c.name == "dir") && next.flags);
    reader.word("dir");
    assert!(reader.next().commands.is_empty());
    reader.word("-w");
    let next = reader.next();
    assert_eq!(next.value.unwrap().1.purpose, "dirs");
    assert!(!next.open && !next.flags);
}

#[test]
fn the_oracle_answers_as_before() {
    let yes = |tool, option| match Specs.option(tool, &[], option) {
        Known::Yes(info) => (info.value, info.attached),
        other => panic!("{tool} {option}: {other:?}"),
    };
    assert_eq!(yes("nmap", "-p"), (Some(ValueKind::Ports), true));
    assert_eq!(yes("nmap", "-sCV"), (None, false));
    assert_eq!(yes("ffuf", "-w"), (Some(ValueKind::Wordlist), false));
    assert_eq!(yes("secretsdump", "-hashes").0, Some(ValueKind::Hash));
    // It is `netexec`, whose spec only has two flags: this is known by heart.
    assert_eq!(find("nxc").unwrap().name(), "netexec");
    assert!(Specs.reader("nxc").is_none());
    assert_eq!(yes("nxc", "-p").0, Some(ValueKind::Password));
    assert_eq!(Specs.option("nmap", &[], "--nope"), Known::No);
    assert_eq!(Specs.option("nmap", &[], "-p80"), Known::Maybe);
    assert_eq!(Specs.option("nobody", &[], "--nope"), Known::Maybe);
    // The spec has two flags of it: nothing can be called wrong.
    assert_eq!(Specs.option("netexec", &[], "--shares"), Known::Maybe);
    assert_eq!(Specs.argument("nmap", 3), ValueKind::Host);
    assert_eq!(Specs.argument("cd", 0), ValueKind::Dir);
    assert!(Specs.reader("nmap").is_some() && Specs.reader("ls").is_none());
}

#[test]
fn the_names_a_tool_is_installed_under() {
    for (name, tool) in [
        ("r2", "radare2"),
        ("mariadb", "mysql"),
        ("netcat", "nc"),
        ("ewp", "evil-winrm-py"),
        ("httpx-toolkit", "httpx"),
        ("/usr/bin/secretsdump.py", "impacket-secretsdump"),
    ] {
        assert_eq!(find(name).unwrap().name(), tool, "{name}");
    }
}

#[test]
fn every_spec_can_be_read() {
    assert!(names().count() > 250);
    for name in names() {
        let tool = find(name).unwrap();
        assert!(!tool.command.name.is_empty());
        for flag in &tool.command.flags {
            for name in &flag.names {
                // Each flag is found by its own name.
                let Seen::Flags(pieces) = Reader::new(tool).word(name) else {
                    panic!("{} {name}", tool.name());
                };
                assert!(
                    matches!(pieces[0].what, What::Flag(found) if found.is(name)),
                    "{} {name}: {pieces:?}",
                    tool.name()
                );
            }
        }
    }
}
