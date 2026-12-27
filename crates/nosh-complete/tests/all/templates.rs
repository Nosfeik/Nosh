use crate::{Lab, request};
use nosh_complete::{Filled, fill};
use nosh_spec::{template, templates};

fn filled(id: &str, vars: &[(&str, Option<&str>)]) -> Filled {
    let mut request = request(" |");
    for (name, value) in vars {
        let value = value.map(str::to_owned);
        request.vars.insert((*name).to_owned(), value);
    }
    fill(template(id).unwrap(), &request, &Lab)
}

/// The holes as they are in the line, the empty ones with their braces.
fn holes(filled: &Filled) -> Vec<(&str, bool)> {
    filled
        .holes
        .iter()
        .map(|h| (&filled.line[h.start..h.end], h.full))
        .collect()
}

#[test]
fn what_is_known_is_written() {
    let nothing = filled("nmap-udp", &[]);
    assert_eq!(
        nothing.line,
        "nmap -sU --top-ports 100 --open {target} -oA nmap/udp"
    );
    assert_eq!(
        holes(&nothing),
        [("100", true), ("{target}", false), ("nmap/udp", true)]
    );
    let target = filled("nmap-udp", &[("TARGET", Some("10.10.10.5"))]);
    assert!(target.line.contains("--open $TARGET -oA"));
}

#[test]
fn a_url_comes_from_the_target() {
    let line = filled("ffuf-dirs", &[("TARGET", Some("10.10.10.5"))]).line;
    assert!(line.starts_with("ffuf -u http://$TARGET/FUZZ -w /home/x/SecLists/Discovery/"));
    let line = filled("ffuf-dirs", &[("URL", Some("https://a.b"))]).line;
    assert!(line.starts_with("ffuf -u $URL/FUZZ"));
}

#[test]
fn between_single_quotes_a_variable_means_nothing() {
    for template in templates() {
        let known = filled(
            template.id,
            &[
                ("TARGET", Some("10.10.10.5")),
                ("DOMAIN", Some("corp.local")),
                ("PASSWORD", None),
                ("LHOST", Some("10.10.14.2")),
            ],
        );
        let mut open = false;
        for (at, c) in known.line.char_indices() {
            open ^= c == '\'' && !known.line[..at].ends_with('\\');
            let rest = &known.line[at..];
            if open && !known.line.contains('"') {
                for name in ["$TARGET", "$DOMAIN", "$PASSWORD", "$LHOST"] {
                    assert!(!rest.starts_with(name), "{}", known.line);
                }
            }
        }
    }
}

#[test]
fn every_hole_is_where_it_says() {
    for template in templates() {
        let filled = filled(template.id, &[]);
        for hole in &filled.holes {
            let text = &filled.line[hole.start..hole.end];
            assert_eq!(text == format!("{{{}}}", hole.label), !hole.full);
            for other in filled.holes.iter().filter(|o| o.same == hole.same) {
                assert_eq!(text, &filled.line[other.start..other.end]);
            }
        }
    }
}
