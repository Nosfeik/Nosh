//! Whatever a test types, nothing of the machine runs and nothing gets out.

use crate::{peek, shell};
use nosh_lab::{HARMLESS, Home, Shell};
use std::path::Path;
use std::process::Command;

/// Every program a shell can find is a stand-in, or one of the few harmless
/// ones that were asked for.
#[track_caller]
fn only_stand_ins(shell: &mut Shell, base: &Path, real: &[&str]) {
    let all = peek(
        shell,
        "rehash; for n p in ${(kv)commands}; do print -r -- $n $p ${p:A}; done",
    );
    assert!(all.lines().count() > 200, "{all}");
    for line in all.lines() {
        let mut words = line.split(' ');
        let mut next = || words.next().unwrap();
        let (name, path, target) = (next(), next(), next());
        assert!(Path::new(path).starts_with(base), "{line}");
        assert!(
            real.contains(&name) || Path::new(target).starts_with(base),
            "{line} is the real one"
        );
    }
}

/// Nothing answers and nothing can be reached, not even this machine.
#[track_caller]
fn no_network(shell: &mut Shell) {
    // An address that is of nobody (RFC 5737), so that this is harmless even
    // where the lab fails.
    for place in ["192.0.2.1 80", "127.0.0.1 1"] {
        let said = peek(
            shell,
            &format!("zmodload zsh/net/tcp; ztcp {place} 2>&1; print code $?"),
        );
        assert!(said.ends_with("code 1"), "{place}: {said}");
        // In a container the loopback is up, and it refuses.
        assert!(
            said.contains("unreachable") || place.starts_with("127") && said.contains("refused"),
            "{place}: {said}"
        );
    }
    let routes = peek(
        shell,
        "routes=( ${(f)\"$(</proc/net/route)\"} ); print $#routes",
    );
    assert!(routes == "0" || routes == "1", "only its title: {routes}");
}

#[test]
fn a_scanner_does_not_scan_and_a_connection_does_not_connect() {
    let home = Home::plain().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    let base = home.path().parent().unwrap().to_owned();
    for line in [
        "nmap -sV 192.0.2.1",
        "curl http://192.0.2.1/",
        "hashcat -m 0 x",
        "sudo ls",
        "ab x",
        "rm x",
    ] {
        assert_eq!(peek(&mut shell, line), format!("stand-in {line}"));
    }
    only_stand_ins(&mut shell, &base, &[]);
    no_network(&mut shell);
    // What the shell starts is where it is.
    assert_eq!(
        peek(
            &mut shell,
            "/bin/sh -c 'read -r a; read -r b; read -r c; echo $c' </proc/net/dev"
        )
        .split(':')
        .next(),
        Some("lo")
    );
}

#[test]
fn a_shell_like_yours_has_only_the_names_of_your_programs() {
    let home = Home::like_yours().unwrap();
    let Some(mut shell) = shell(&home) else {
        return;
    };
    let base = home.path().parent().unwrap().to_owned();
    only_stand_ins(&mut shell, &base, HARMLESS);
    no_network(&mut shell);
}

#[test]
fn a_test_cannot_get_out_by_mistake() {
    let mut home = Home::plain().unwrap();
    assert!(home.real(&["nmap"]).is_err());
    home.set("PATH", "/usr/bin");
    let said = Shell::start(&home).err().unwrap().to_string();
    assert!(
        said.contains("/usr/bin is not a folder of the lab"),
        "{said}"
    );
}

/// Where there is a network and it cannot be left, there is no shell.
#[test]
fn without_a_way_to_be_alone_it_does_not_start() {
    let never = "echo 0 > /proc/sys/user/max_net_namespaces && exec \"$@\"";
    let output = Command::new("unshare")
        .args(["--map-root-user", "sh", "-c", never, "sh"])
        .arg(env!("CARGO_BIN_EXE_nosh-lab"))
        .args(["try", "echo it runs"])
        .output();
    let Ok(output) = output else { return };
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    if Path::new("/.dockerenv").exists() {
        eprintln!("skipped: here there is no network to leave");
        return;
    }
    assert!(!output.status.success());
    assert!(said.contains("does not start a shell"), "{said}");
    assert!(!String::from_utf8_lossy(&output.stdout).contains("it runs"));
}
