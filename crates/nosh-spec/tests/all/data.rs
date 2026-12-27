//! Tables, wordlists and templates.

use nosh_spec::{
    Lang, TemplatePiece, search, suggestions, summaries, table, template, templates, wordlists,
};

#[test]
fn tables() {
    let modes = table("hashcat-modos");
    let ntlm = modes.iter().find(|m| m.value == "1000").unwrap();
    assert_eq!(ntlm.text.en, "NTLM");
    assert!(
        table("nmap-scripts")
            .iter()
            .any(|s| s.group && s.value == "vuln")
    );
    assert!(table("nothing").is_empty());
    assert!(suggestions("method").iter().any(|m| m.value == "PROPFIND"));
}

#[test]
fn lists() {
    let dirs = wordlists::purpose("dirs").unwrap();
    assert_eq!(dirs.text.get(Lang::Es), "Directorios");
    for purpose in wordlists::purposes() {
        for list in &purpose.lists {
            assert!(
                wordlists::roots().iter().any(|r| r.id == list.root),
                "{}",
                list.root
            );
        }
    }
    assert!(
        summaries()
            .iter()
            .any(|t| t.name == "nmap" && t.category == "network")
    );
}

#[test]
fn the_holes_of_a_template() {
    let pieces = template("nmap-completo").unwrap().pieces();
    let holes: Vec<_> = pieces
        .iter()
        .filter_map(|p| match p {
            TemplatePiece::Hole(h) => Some((h.kind.name(), h.default)),
            TemplatePiece::Text(_) => None,
        })
        .collect();
    assert_eq!(
        holes,
        [("int", "5000"), ("target", ""), ("outfile", "nmap/todos")]
    );
    // `{{` is a brace.
    let text: String = template("nmap-hosts")
        .unwrap()
        .pieces()
        .iter()
        .map(|p| match p {
            TemplatePiece::Text(text) => text.as_str(),
            TemplatePiece::Hole(_) => "@",
        })
        .collect();
    assert_eq!(text, "nmap -sn @ -oG - | awk '/Up$/{print $2}'");
}

#[test]
fn no_hole_is_left_as_text() {
    for template in templates() {
        for piece in template.pieces() {
            if let TemplatePiece::Text(text) = piece {
                assert!(
                    !text.contains("{url") && !text.contains("{target") && !text.contains("{out"),
                    "{}: {text}",
                    template.id
                );
            }
        }
    }
}

#[test]
fn templates_by_words() {
    let first = |words: &str| search(words).first().map(|t| t.tool);
    assert_eq!(first("nmap"), Some("nmap"));
    assert!(search("nmap udp").iter().any(|t| t.id == "nmap-udp"));
    // Without its accent, and in capitals.
    assert!(
        search("RÁPIDO nmap")
            .iter()
            .any(|t| t.id == "nmap-completo")
    );
    assert!(search("nmap nothing-like-this").is_empty());
}
