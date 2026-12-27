use crate::{Lab, answer, answer_with, items, loose, suffix, values};
use nosh_complete::{Request, Suffix, What, offer};

/// The note of a candidate.
fn note(answer: &nosh_complete::Answer, value: &str) -> String {
    items(answer)
        .iter()
        .find(|i| i.value == value)
        .unwrap_or_else(|| panic!("no {value} in {:?}", values(answer)))
        .note
        .clone()
}

#[test]
fn flags_with_what_they_do() {
    let all = answer("nmap -|");
    assert_eq!(note(&all, "-sV"), "Versión de los servicios");
    assert_eq!(all.groups[0].tag, "options");
    assert_eq!(values(&answer("nmap --min-ra|")), ["--min-rate"]);
    // Nothing is typed, and the tool takes nothing but flags.
    assert!(values(&answer("ffuf |")).contains(&"-u"));
    // It takes a target: that is what goes there.
    assert!(!values(&answer("nmap |")).contains(&"-sV"));
}

#[test]
fn the_flags_that_are_missing_go_first() {
    assert_eq!(values(&answer("gobuster dir |"))[..2], ["-u", "--url"]);
    assert_eq!(
        values(&answer("gobuster dir -u x |"))[..2],
        ["-w", "--wordlist"]
    );
}

#[test]
fn a_flag_that_is_there_is_not_offered_again() {
    assert!(!values(&answer("ffuf -u x -|")).contains(&"-u"));
    assert!(!values(&answer("ffuf -| -u x")).contains(&"-u"));
    assert!(values(&answer("ffuf -H a -|")).contains(&"-H"));
}

#[test]
fn how_each_tool_joins_its_flags() {
    // Go takes one dash or two.
    assert_eq!(values(&answer("ffuf --rat|")), ["--rate"]);
    assert_eq!(suffix(&answer("john --form|")), Suffix::Sign('='));
    let speed = answer("nmap -T|");
    assert_eq!((speed.skip, values(&speed)[4]), (2, "4"));
    let more = answer("curl -sk|");
    assert_eq!(more.skip, 3);
    assert!(values(&more).contains(&"L") && !values(&more).contains(&"s"));
    let scan = answer("nmap -sCV|");
    assert!(values(&scan).contains(&"U"));
}

#[test]
fn sub_commands() {
    let all = answer("gobuster |");
    assert_eq!(note(&all, "dir"), "Directorios y archivos");
    assert!(values(&answer("apktool |")).contains(&"decode"));
    assert!(values(&answer("adb shell |")).contains(&"pm"));
}

#[test]
fn another_command_line_is_for_zsh() {
    let what = |line: &str| answer(line).groups.pop().unwrap().what;
    assert_eq!(what("adb shell ls -|"), What::Line(2));
    assert_eq!(what("adb shell l|"), What::Line(2));
}

#[test]
fn values_that_are_a_closed_list() {
    let speed = answer("nmap --script=vul|");
    assert_eq!(speed.skip, 9);
    assert!(values(&speed).contains(&"vuln"));
    let methods = answer("curl -X P|");
    assert_eq!(values(&methods)[..2], ["POST", "PUT"]);
    // What is in the list already is not offered.
    let codes = answer("ffuf -mc 200,40|");
    assert_eq!((codes.skip, suffix(&codes)), (4, Suffix::Sign(',')));
    assert!(values(&codes).contains(&"403"));
    assert!(!values(&answer("ffuf -mc 200,403,|")).contains(&"403"));
}

#[test]
fn a_table_by_its_number_or_its_name() {
    assert!(values(&answer("hashcat -m 131|")).contains(&"13100"));
    let named = answer("hashcat -m kerberoast|");
    assert!(values(&named).contains(&"13100") && loose(&named));
    assert_eq!(note(&answer("hashcat -m 100|"), "1000"), "NTLM");
    // zsh would not take it: the case is not the same.
    let formats = answer("john --format=raw-md5|");
    assert!(values(&formats).contains(&"Raw-MD5") && loose(&formats));
}

#[test]
fn wordlists_that_are_here_by_what_they_are_for() {
    let dirs = answer("ffuf -w |");
    assert_eq!(
        values(&dirs),
        [
            "/home/x/SecLists/Discovery/Web-Content/raft-medium-directories.txt",
            "/home/x/SecLists/Discovery/Web-Content/common.txt",
        ]
    );
    let first = items(&dirs)[0];
    assert_eq!(first.shown, "raft-medium-directories.txt");
    assert_eq!(first.note, "SecLists · 250 KB");
    assert!(dirs.groups.iter().any(|g| g.what == What::Files("")));
    assert_eq!(values(&answer("ffuf -w comm|")).len(), 1);
    // Whoever writes a path knows where it goes.
    assert!(values(&answer("ffuf -w /usr/|")).is_empty());
    // Its first argument is the hash; the second, the passwords.
    assert_eq!(items(&answer("hashcat h |"))[0].shown, "rockyou.txt");
}

#[test]
fn files_by_their_extension() {
    let what = |line: &str| answer(line).groups.pop().unwrap().what;
    assert!(matches!(what("apktool d |"), What::Files(p) if p.contains("apk")));
    assert_eq!(what("nmap -iL |"), What::Files(""));
    assert_eq!(what("apktool d x.apk -o |"), What::Dirs);
}

#[test]
fn this_machine_and_the_hosts_it_knows() {
    let interfaces = answer("nmap -e |");
    assert_eq!(values(&interfaces), ["tun0", "eth0", "lo"]);
    assert_eq!(note(&interfaces, "tun0"), "10.10.14.2");
    let hosts = answer("nmap |");
    assert_eq!(note(&hosts, "dc01"), "10.10.10.5");
    // By what is known of it: its name gives its address.
    assert_eq!(values(&answer("nmap 10.10.10.|")), ["10.10.10.5"]);
}

#[test]
fn the_variables_of_the_session() {
    let vars = ["TARGET=10.10.10.9", "PASSWORD"];
    let targets = answer_with(&vars, "nmap |");
    assert_eq!(values(&targets)[0], "$TARGET");
    assert_eq!(note(&targets, "$TARGET"), "10.10.10.9");
    assert_eq!(
        values(&answer_with(&vars, "nmap 10.10.10.9|"))[0],
        "10.10.10.9"
    );
    // `$` means nothing between single quotes.
    assert!(!values(&answer_with(&vars, "nmap '|")).contains(&"$TARGET"));
    assert_eq!(
        values(&answer_with(&vars, "ffuf -u |"))[..2],
        ["http://$TARGET/", "https://$TARGET/"]
    );
    assert!(
        values(&answer("nmap |"))
            .iter()
            .all(|v| !v.starts_with('$'))
    );
    // Of a password, only that there is one.
    let port = answer_with(&["RPORT=8443"], "nmap -p |");
    assert_eq!(values(&port)[0], "$RPORT");
    let password = answer_with(&vars, "gobuster dir -P |");
    assert_eq!(note(&password, "$PASSWORD"), "••••••");
}

#[test]
fn the_targets_of_the_engagement() {
    let vars = [
        "NOSH_TARGETS=10.10.10.9\n10.10.10.0/24\n10.10.10.7",
        "TARGET=10.10.10.9",
    ];
    let all = answer_with(&vars, "nmap |");
    assert_eq!(
        values(&all)[..3],
        ["$TARGET", "10.10.10.0/24", "10.10.10.7"]
    );
    // One machine is not a network.
    let one = answer_with(&vars, "nmap --dns-servers |");
    assert_eq!(values(&one), ["10.10.10.5"]);
}

#[test]
fn what_is_quoted_stays_quoted() {
    // `-H "Auth`: the quote is not counted, zsh keeps it apart.
    let header = answer("ffuf -H \"Auth|");
    assert_eq!(header.skip, 0);
    assert!(values(&header).contains(&"Authorization: Bearer "));
    // An escape is one letter of the text and two of the line.
    let escaped = Request {
        before: vec!["nmap".to_owned()],
        typed: "--script=a\\ b,vul".to_owned(),
        ..Request::default()
    };
    assert_eq!(offer(&escaped, &Lab).skip, 14);
}

#[test]
fn a_command_nobody_knows() {
    assert!(answer("nothing -|").groups.is_empty());
    let nothing = answer("nmap --min-rate |").groups.remove(0);
    assert_eq!(nothing.what, What::Message);
    assert!(nothing.title.contains("paquetes"), "{}", nothing.title);
}

#[test]
fn commands_that_run_another() {
    let what = |line: &str| answer(line).groups.pop().unwrap().what;
    assert_eq!(what("proxychains4 -q nmap -|"), What::Line(2));
    assert_eq!(what("proxychains4 -q nm|"), What::Line(2));
    assert_eq!(what("proxychains4 |"), What::Line(1));
}

#[test]
fn the_mode_that_fits_the_hash() {
    assert_eq!(values(&answer("hashcat tgs.txt -m |"))[0], "13100");
    assert_eq!(values(&answer("hashcat -m | -a 0 tgs.txt"))[0], "13100");
    assert_eq!(
        values(&answer("hashcat 8846f7eaee8fb117ad06bdd830b7586c -m |")),
        ["0", "1000"]
    );
    assert!(values(&answer("hashcat -m |")).len() > 700);
    // Who writes a mode knows which.
    assert!(values(&answer("hashcat tgs.txt -m 1|")).len() > 1);
}
