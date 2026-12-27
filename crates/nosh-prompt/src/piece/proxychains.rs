//! Through what `proxychains` would go out, while the line starts with it.
//! With `with = []`, in a shell that runs inside of it.

use super::{Around, Cost, Does, Group, Icon, Kind, Said, Tones};
use nosh_config::Token;
use std::path::{Path, PathBuf};

pub const KIND: Kind = Kind {
    title: ["Proxychains", "Proxychains"],
    group: Group::Work,
    cost: Cost::File,
    does: Does::Find(find),
    icon: Icon::new("\u{f0c1}").plain("⛓", ""),
    tones: Tones::new(Token::Option),
    turn: 60,
    row: Some(60),
    word: ["por", "through"],
    with: &["proxychains", "proxychains4"],
    vars: &["PROXYCHAINS_CONF_FILE", "LD_PRELOAD"],
    sample: "socks5 127.0.0.1:1080",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let always = around.own.list("with").is_some_and(|with| with.is_empty());
    let loaded = around
        .var("LD_PRELOAD")
        .is_some_and(|l| l.contains("proxychains"));
    if always && !loaded {
        return None;
    }
    // The first one there is, in the order proxychains looks for them.
    let home = &around.here.home;
    let files = [
        around
            .var("PROXYCHAINS_CONF_FILE")
            .map(|file| around.cwd().join(file)),
        Some(around.cwd().join("proxychains.conf")),
        Some(home.join(".proxychains/proxychains.conf")),
        Some(PathBuf::from("/etc/proxychains.conf")),
        Some(PathBuf::from("/etc/proxychains4.conf")),
    ];
    let read = |file: PathBuf| around.read(Path::new(&file));
    say(&files.into_iter().flatten().find_map(read)?)
}

/// The proxies of `[ProxyList]`: kind, address and port. A user and its
/// password can come after them, and are not for a prompt.
fn say(text: &str) -> Option<Said> {
    let list = text
        .lines()
        .map(str::trim)
        .skip_while(|line| !line.eq_ignore_ascii_case("[ProxyList]"))
        .skip(1)
        .filter(|line| !line.is_empty() && !line.starts_with('#'));
    let mut proxies = list.filter_map(|line| {
        let mut words = line.split_whitespace();
        let (kind, host, port) = (words.next()?, words.next()?, words.next()?);
        port.parse::<u16>().ok()?;
        Some((kind.to_owned(), format!("{host}:{port}")))
    });
    let (kind, address) = proxies.next()?;
    let more = match proxies.count() {
        0 => String::new(),
        more => format!(" +{more}"),
    };
    Some(Said::new(format!("{kind} {address}{more}")).short(address))
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::says;
    use super::*;
    use nosh_config::section::Piece;

    #[test]
    fn the_list_of_proxies() {
        let text = "strict_chain\n# socks4 1.1.1.1 1\n[ProxyList]\n# mine\n\
                    socks5  127.0.0.1 1080 lab hunter2\nhttp 10.10.11.5 3128\n";
        let said = say(text).unwrap();
        assert_eq!(said.text, "socks5 127.0.0.1:1080 +1");
        assert_eq!(said.short.as_deref(), Some("127.0.0.1:1080"));
        assert_eq!(say("[ProxyList]\nsocks5 localhost\n"), None);
        assert_eq!(say("socks5 127.0.0.1 1080\n"), None);
    }

    #[test]
    fn in_force_for_the_whole_shell() {
        let dir = std::env::temp_dir().join(format!("nosh-chains-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("lab.conf"), "[ProxyList]\nsocks4 127.0.0.1 9050\n").unwrap();
        let conf = "PROXYCHAINS_CONF_FILE=lab.conf";
        let inside = "LD_PRELOAD=/usr/lib/libproxychains4.so";
        let ask = |vars: &[&str], own: &[&str]| {
            says(Piece::Proxychains, &dir, vars, own).map(|said| said.text)
        };
        let want = Some("socks4 127.0.0.1:9050".to_owned());
        assert_eq!(ask(&[conf], &[]), want);
        assert_eq!(ask(&[conf], &["with="]), None);
        assert_eq!(ask(&[conf, inside], &["with="]), want);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
