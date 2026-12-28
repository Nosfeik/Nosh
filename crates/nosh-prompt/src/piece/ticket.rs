//! The Kerberos ticket in force, `KRB5CCNAME`: whose it is and what is left of
//! it. The keys in the file are stepped over, never kept.

use super::{Around, Cost, Does, Group, Icon, Kind, Said, State, Tones};
use nosh_config::Token;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const KIND: Kind = Kind {
    title: ["Ticket", "Ticket"],
    group: Group::Work,
    cost: Cost::Slow {
        trust: Duration::from_secs(5),
    },
    does: Does::Find(find),
    icon: Icon::new("\u{f145}").plain("✦", "krb"),
    tones: Tones::new(Token::Accent),
    turn: 36,
    row: Some(36),
    word: ["ticket de", "ticket of"],
    vars: &["KRB5CCNAME"],
    sample: "svc_web 7h",
    sampled: State::Theirs,
    ..Kind::NEW
};

/// Nobody has one of more than this.
const BIG: u64 = 1 << 20;

fn find(around: &Around) -> Option<Said> {
    let file = file(around.var("KRB5CCNAME")?, around.cwd())?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).ok()?.as_secs();
    Some(match read(&file) {
        Some(bytes) => say(&cache(&bytes)?, now),
        // The next tool would say it with a long error.
        None => {
            let name = file.file_name()?.to_string_lossy();
            Said::new(format!("× {}", crate::text::middle(&name, 24))).state(State::Wrong)
        }
    })
}

/// The file of a cache. The ones in the kernel or in a service (`KEYRING:`,
/// `KCM:`) have none, and nothing is said of them.
fn file(name: &str, cwd: &Path) -> Option<PathBuf> {
    if let Some(folder) = name.strip_prefix("DIR:") {
        return Some(match folder.strip_prefix(':') {
            Some(file) => cwd.join(file),
            None => {
                let folder = cwd.join(folder);
                let primary = std::fs::read_to_string(folder.join("primary")).ok();
                folder.join(primary.as_deref().map_or("tkt", str::trim))
            }
        });
    }
    let path = name.strip_prefix("FILE:").unwrap_or(name);
    let other = path
        .split_once(':')
        .is_some_and(|(kind, _)| kind.bytes().all(|b| b.is_ascii_uppercase()));
    (!other).then(|| cwd.join(path))
}

fn read(path: &Path) -> Option<Vec<u8>> {
    if !std::fs::metadata(path).ok()?.is_file() {
        return None;
    }
    let mut bytes = Vec::new();
    let file = std::fs::File::open(path).ok()?;
    file.take(BIG).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn say(cache: &Cache, now: u64) -> Said {
    let who = crate::text::middle(&cache.who, 24);
    let left = u64::from(cache.until).saturating_sub(now);
    let (text, state) = match left {
        0 => (format!("× {who}"), State::Wrong),
        1..3600 => (format!("{who} {}m", left.div_ceil(60)), State::Attention),
        _ => (format!("{who} {}h", left / 3600), State::Theirs),
    };
    Said::new(text).short(who).state(state)
}

#[derive(Debug, PartialEq, Eq)]
struct Cache {
    /// The user, without the realm.
    who: String,
    /// When its ticket for tickets ends, or else the last of the others.
    until: u32,
}

/// Reads a cache of version 3 or 4: all the numbers are big-endian.
fn cache(bytes: &[u8]) -> Option<Cache> {
    let mut at = Reader(bytes);
    let version = match at.take(2)? {
        [5, version @ (3 | 4)] => *version,
        _ => return None,
    };
    if version == 4 {
        let header = at.short()?;
        at.take(header.into())?;
    }
    let who = at.principal()?.0;
    let (mut first, mut last) = (None, None);
    while !at.0.is_empty() {
        // Half a ticket: somebody is writing it.
        let Some((server, until)) = at.ticket(version) else {
            break;
        };
        // Notes of the library, not tickets.
        if server.starts_with("krb5_ccache_conf_data") {
            continue;
        }
        if server.starts_with("krbtgt/") {
            first = first.max(Some(until));
        }
        last = last.max(Some(until));
    }
    Some(Cache {
        who,
        until: first.or(last)?,
    })
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(taken)
    }

    fn short(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?))
    }

    fn long(&mut self) -> Option<u32> {
        Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?))
    }

    /// Bytes with their length before them.
    fn data(&mut self) -> Option<&'a [u8]> {
        let count = self.long()?;
        self.take(count as usize)
    }

    /// A name, `svc_web` or `cifs/dc01.olmeca.htb`, and its realm.
    fn principal(&mut self) -> Option<(String, String)> {
        self.long()?;
        let parts = self.long()?;
        let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
        let realm = text(self.data()?);
        let mut name = Vec::new();
        for _ in 0..parts {
            name.push(text(self.data()?));
        }
        Some((name.join("/"), realm))
    }

    /// For which service a ticket is, and when it ends.
    fn ticket(&mut self, version: u8) -> Option<(String, u32)> {
        self.principal()?;
        let server = self.principal()?.0;
        // The key.
        self.take(if version == 3 { 4 } else { 2 })?;
        self.data()?;
        let _granted = self.long()?;
        let _starts = self.long()?;
        let until = self.long()?;
        let _renewable = self.long()?;
        // Whether it is for a user, and the flags.
        self.take(5)?;
        // Addresses, and what goes with the ticket.
        for _ in 0..2 {
            for _ in 0..self.long()? {
                self.short()?;
                self.data()?;
            }
        }
        // The ticket, and a second one.
        self.data()?;
        self.data()?;
        Some((server, until))
    }
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::says;
    use super::*;
    use nosh_config::section::Piece;

    fn data(out: &mut Vec<u8>, bytes: &[u8]) {
        out.extend((bytes.len() as u32).to_be_bytes());
        out.extend(bytes);
    }

    fn principal(out: &mut Vec<u8>, name: &str) {
        out.extend(1u32.to_be_bytes());
        out.extend((name.split('/').count() as u32).to_be_bytes());
        data(out, b"OLMECA.HTB");
        for part in name.split('/') {
            data(out, part.as_bytes());
        }
    }

    /// A cache as the library writes it, with made-up tickets.
    fn made(tickets: &[(&str, u32)]) -> Vec<u8> {
        let mut out = vec![5, 4, 0, 12, 0, 1, 0, 8, 0, 0, 0, 0, 0, 0, 0, 0];
        principal(&mut out, "svc_web");
        for (server, until) in tickets {
            principal(&mut out, "svc_web");
            principal(&mut out, server);
            out.extend(18u16.to_be_bytes());
            data(&mut out, &[0; 32]);
            for time in [1, 1, *until, 0] {
                out.extend(time.to_be_bytes());
            }
            out.extend([0; 5]);
            out.extend(1u32.to_be_bytes());
            out.extend(2u16.to_be_bytes());
            data(&mut out, &[10, 10, 14, 7]);
            out.extend(0u32.to_be_bytes());
            data(&mut out, b"ticket");
            data(&mut out, b"");
        }
        out
    }

    #[test]
    fn whose_it_is_and_until_when() {
        let bytes = made(&[
            ("krb5_ccache_conf_data/pa_type", 0),
            ("krbtgt/OLMECA.HTB", 40_000),
            ("cifs/dc01.olmeca.htb", 90_000),
        ]);
        let cache = cache(&bytes).unwrap();
        assert_eq!((cache.who.as_str(), cache.until), ("svc_web", 40_000));
        for (now, text, state) in [
            (10_000, "svc_web 8h", State::Theirs),
            (14_000, KIND.sample, KIND.sampled),
            (39_000, "svc_web 17m", State::Attention),
            (40_000, "× svc_web", State::Wrong),
        ] {
            let want = Said::new(text).short("svc_web").state(state);
            assert_eq!(say(&cache, now), want, "{now}");
        }
    }

    #[test]
    fn one_for_a_service_alone() {
        let bytes = made(&[("cifs/dc01.olmeca.htb", 90_000)]);
        assert_eq!(cache(&bytes).unwrap().until, 90_000);
    }

    #[test]
    fn what_is_not_a_cache() {
        let good = made(&[("krbtgt/OLMECA.HTB", 40_000)]);
        for bytes in [&b""[..], b"\x05", b"\x05\x02\x00", b"doIFqj", &good[..40]] {
            assert_eq!(cache(bytes), None);
        }
        // Lengths that lie.
        let mut lies = good;
        lies[16..24].fill(0xff);
        assert_eq!(cache(&lies), None);
        // A cache without tickets says nothing.
        assert_eq!(cache(&made(&[])), None);
    }

    #[test]
    fn where_it_is() {
        let cwd = Path::new("/work");
        for (name, path) in [
            ("admin.ccache", Some("/work/admin.ccache")),
            ("FILE:/tmp/krb5cc_1000", Some("/tmp/krb5cc_1000")),
            ("DIR::/tmp/cc/tkt1", Some("/tmp/cc/tkt1")),
            ("KEYRING:persistent:1000", None),
            ("KCM:1000", None),
        ] {
            assert_eq!(file(name, cwd), path.map(PathBuf::from), "{name}");
        }
        let lost = says(Piece::Ticket, cwd, &["KRB5CCNAME=admin.ccache"], &[]);
        let want = Said::new("× admin.ccache").state(State::Wrong);
        assert_eq!(lost, Some(want));
        assert_eq!(says(Piece::Ticket, cwd, &[], &[]), None);
    }
}
