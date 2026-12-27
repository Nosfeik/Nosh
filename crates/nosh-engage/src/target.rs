//! What can be a target, and whether the scope covers it. Nothing is
//! resolved: a name is only ever compared with names.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// A target as it was written, and what it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    /// `10.10.10.5`, `10.10.10.0/24`, `dc01.corp.local:8443`, `https://x/y`.
    /// Never the user and password a URL may have had.
    pub text: String,
    /// Only the machine or the network: what `$TARGET` is.
    pub host: String,
    pub port: Option<u16>,
    /// It was a URL: `$URL` is `text`.
    pub url: bool,
    pub place: Place,
}

/// Where a target is, to compare it with the scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// `10.10.10.5`, `10.10.10.1-254`, `10.0.*.1`: what each number can be.
    Four([(u8, u8); 4]),
    /// `10.10.10.0/24`, `10.0.0.1-10.0.0.9`: from one to the other.
    Between(u32, u32),
    Six(Ipv6Addr, u8),
    /// In lower case. A scope can start with `*.`.
    Name(String),
}

/// Why something is not a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bad {
    /// It has the shape of an address, and it is not one: `10.10.10.256`.
    Address,
    Name,
}

/// Whether the scope covers a target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    In,
    Out,
    /// Nothing to compare it with: no scope, or one of names and an address.
    Unknown,
}

impl Target {
    pub fn parse(text: &str) -> Result<Self, Bad> {
        let text = text.trim();
        let (scheme, rest) = match text.split_once("://") {
            Some((scheme, rest)) => (Some(scheme), rest),
            None => (None, text.strip_prefix("//").unwrap_or(text)),
        };
        let network = scheme.is_none()
            && rest
                .rsplit_once('/')
                .is_some_and(|(_, mask)| mask.parse::<u8>().is_ok());
        let end = if network {
            rest.len()
        } else {
            rest.find(['/', '?', '#']).unwrap_or(rest.len())
        };
        let (authority, tail) = rest.split_at(end);
        // A password in a URL is not part of where the target is.
        let machine = authority.rsplit('@').next().unwrap_or_default();
        let (host, port) = port(machine);
        let port = match port {
            Some(port) => Some(port.parse::<u16>().map_err(|_| Bad::Name)?),
            None => None,
        };
        let url = scheme.is_some() || (!tail.is_empty() && !text.starts_with("//"));
        let text = match scheme {
            Some(scheme) => format!("{scheme}://{machine}{tail}"),
            None if url => format!("{machine}{tail}"),
            None => machine.to_owned(),
        };
        Ok(Self {
            place: Place::parse(host)?,
            host: host.trim_matches(['[', ']']).to_owned(),
            text,
            port,
            url,
        })
    }

    /// What there is room for in a prompt: the host, and its port.
    pub fn shown(&self) -> String {
        match self.port {
            Some(port) if self.host.contains(':') => format!("[{}]:{port}", self.host),
            Some(port) => format!("{}:{port}", self.host),
            None => self.host.clone(),
        }
    }
}

/// `host:8443`, `[::1]:80`. An IPv6 address without brackets has no port.
fn port(text: &str) -> (&str, Option<&str>) {
    if let Some(end) = text.find(']') {
        return (&text[..=end], text[end + 1..].strip_prefix(':'));
    }
    match text.split_once(':') {
        Some((host, port)) if !port.contains(':') => (host, Some(port)),
        _ => (text, None),
    }
}

impl Place {
    pub fn parse(text: &str) -> Result<Self, Bad> {
        if let Some(four) = octets(text)? {
            return Ok(Self::Four(four));
        }
        if let Some((address, mask)) = text.split_once('/') {
            return network(address, mask);
        }
        if let Some((from, to)) = text.split_once('-')
            && let (Ok(from), Ok(to)) = (from.parse::<Ipv4Addr>(), to.parse::<Ipv4Addr>())
        {
            let (from, to) = (u32::from(from), u32::from(to));
            return (from <= to)
                .then_some(Self::Between(from, to))
                .ok_or(Bad::Address);
        }
        let bare = text.trim_matches(['[', ']']);
        if bare.contains(':') {
            let bare = bare.split('%').next().unwrap_or_default();
            return bare
                .parse()
                .map(|six| Self::Six(six, 128))
                .map_err(|_| Bad::Address);
        }
        name(text).map(Self::Name)
    }

    pub fn covers(&self, other: &Self) -> Scope {
        let answer = |yes: bool| if yes { Scope::In } else { Scope::Out };
        match (self, other) {
            (Self::Name(own), Self::Name(other)) => answer(match own.strip_prefix("*.") {
                Some(domain) => other
                    .strip_suffix(domain)
                    .is_some_and(|rest| rest.len() > 1 && rest.ends_with('.')),
                None => own == other,
            }),
            (Self::Name(_), _) | (_, Self::Name(_)) => Scope::Unknown,
            (Self::Six(own, mask), Self::Six(other, theirs)) => {
                let keep = |a: &Ipv6Addr| {
                    let shift = 128 - u32::from(*mask);
                    u128::from(*a).checked_shr(shift).unwrap_or(0)
                };
                answer(theirs >= mask && keep(own) == keep(other))
            }
            // The first and the last: all that is between them is of the same
            // network in anything one would write.
            _ => match other.ends() {
                Some((first, last)) => answer(self.has(first) && self.has(last)),
                None => Scope::Out,
            },
        }
    }

    fn ends(&self) -> Option<(u32, u32)> {
        match self {
            Self::Four(four) => {
                let at = |f: fn(&(u8, u8)) -> u8| u32::from_be_bytes(four.each_ref().map(f));
                Some((at(|n| n.0), at(|n| n.1)))
            }
            Self::Between(from, to) => Some((*from, *to)),
            _ => None,
        }
    }

    fn has(&self, address: u32) -> bool {
        match self {
            Self::Four(four) => four
                .iter()
                .zip(address.to_be_bytes())
                .all(|((from, to), n)| (from..=to).contains(&&n)),
            Self::Between(from, to) => (from..=to).contains(&&address),
            _ => false,
        }
    }

    /// The address, when it is only one.
    pub fn address(&self) -> Option<IpAddr> {
        match self {
            Self::Six(six, 128) => Some(IpAddr::V6(*six)),
            _ => self
                .ends()
                .filter(|(first, last)| first == last)
                .map(|(one, _)| IpAddr::V4(Ipv4Addr::from(one))),
        }
    }
}

/// Four numbers with dots, each one a number, a range or a `*`. `Err` when
/// they are that and one is too large.
fn octets(text: &str) -> Result<Option<[(u8, u8); 4]>, Bad> {
    let parts: Vec<&str> = text.split('.').collect();
    let number = |t: &str| !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit());
    let good = |p: &&str| *p == "*" || p.splitn(2, '-').all(number);
    if parts.len() != 4 || !parts.iter().all(good) {
        return Ok(None);
    }
    let mut four = [(0, 0); 4];
    for (place, part) in four.iter_mut().zip(parts) {
        if part == "*" {
            *place = (0, 255);
            continue;
        }
        let (from, to) = part.split_once('-').unwrap_or((part, part));
        let read = |t: &str| t.parse::<u8>().map_err(|_| Bad::Address);
        *place = (read(from)?, read(to)?);
        if place.0 > place.1 {
            return Err(Bad::Address);
        }
    }
    Ok(Some(four))
}

fn network(address: &str, mask: &str) -> Result<Place, Bad> {
    let mask: u8 = mask.parse().map_err(|_| Bad::Address)?;
    if let Ok(four) = address.parse::<Ipv4Addr>() {
        if mask > 32 {
            return Err(Bad::Address);
        }
        let hosts = u32::MAX.checked_shr(u32::from(mask)).unwrap_or(0);
        let from = u32::from(four) & !hosts;
        return Ok(Place::Between(from, from | hosts));
    }
    let six = address.parse::<Ipv6Addr>().map_err(|_| Bad::Address)?;
    (mask <= 128)
        .then_some(Place::Six(six, mask))
        .ok_or(Bad::Address)
}

fn name(text: &str) -> Result<String, Bad> {
    let text = text.strip_suffix('.').unwrap_or(text);
    let label = |l: &str| {
        (1..=63).contains(&l.len())
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_'))
    };
    let plain = text.strip_prefix("*.").unwrap_or(text);
    let good =
        text.len() <= 253 && plain.split('.').all(label) && plain.contains(char::is_alphabetic);
    good.then(|| text.to_lowercase()).ok_or(Bad::Name)
}

/// What can be touched and what cannot, out of what was written. A line that is
/// not an address nor a name is a note, and says nothing here.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rules {
    inside: Vec<Place>,
    outside: Vec<Place>,
}

impl Rules {
    /// `10.10.11.0/24`, `*.olmeca.htb`, `!10.10.11.1`, `de 9 a 18 h`.
    pub fn new<T: AsRef<str>>(lines: &[T]) -> Self {
        let mut rules = Self::default();
        for line in lines {
            let line = line.as_ref().trim();
            let (list, line) = match line.strip_prefix('!') {
                Some(rest) => (&mut rules.outside, rest.trim()),
                None => (&mut rules.inside, line),
            };
            if let Some(place) = Self::place(line) {
                list.push(place);
            }
        }
        rules
    }

    /// Whether a line of the scope is a place and not a note.
    pub fn place(line: &str) -> Option<Place> {
        let place = match Target::parse(line) {
            Ok(target) => Ok(target.place),
            Err(_) => Place::parse(line),
        };
        // `contrato` or `noche` are words, not machines.
        place
            .ok()
            .filter(|p| !matches!(p, Place::Name(name) if !name.contains('.')))
    }

    pub fn is_empty(&self) -> bool {
        self.inside.is_empty() && self.outside.is_empty()
    }

    pub fn check(&self, place: &Place) -> Scope {
        if self.outside.iter().any(|o| o.covers(place) == Scope::In) {
            return Scope::Out;
        }
        let mut answer = Scope::Unknown;
        for own in &self.inside {
            match own.covers(place) {
                Scope::In => return Scope::In,
                Scope::Out => answer = Scope::Out,
                Scope::Unknown => {}
            }
        }
        answer
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_is_read() {
        let cases = [
            ("10.10.10.5", "10.10.10.5", None, false),
            (" 10.10.10.5 ", "10.10.10.5", None, false),
            ("10.10.10.0/24", "10.10.10.0/24", None, false),
            ("10.10.10.1-254", "10.10.10.1-254", None, false),
            ("10.10.10.*", "10.10.10.*", None, false),
            ("dc01", "dc01", None, false),
            ("Portal.Olmeca.htb", "Portal.Olmeca.htb", None, false),
            (
                "portal.olmeca.htb:8443",
                "portal.olmeca.htb",
                Some(8443),
                false,
            ),
            (
                "https://portal.olmeca.htb:8443/a?b=1",
                "portal.olmeca.htb",
                Some(8443),
                true,
            ),
            ("portal.olmeca.htb/login", "portal.olmeca.htb", None, true),
            ("//10.10.10.5/C$", "10.10.10.5", None, false),
            ("dead:beef::1", "dead:beef::1", None, false),
            ("[dead:beef::1]:80", "dead:beef::1", Some(80), false),
            ("dead:beef::/64", "dead:beef::/64", None, false),
            ("com.banco.movil", "com.banco.movil", None, false),
        ];
        for (text, host, port, url) in cases {
            let target = Target::parse(text).unwrap_or_else(|e| panic!("{text}: {e:?}"));
            assert_eq!(target.host, host, "{text}");
            assert_eq!((target.port, target.url), (port, url), "{text}");
        }
        assert_eq!(
            Target::parse("https://x.htb:8443/a").unwrap().shown(),
            "x.htb:8443"
        );
    }

    #[test]
    fn the_password_of_a_url_does_not_stay() {
        let target = Target::parse("https://admin:Verano2026!@x.htb/a").unwrap();
        assert_eq!(target.text, "https://x.htb/a");
        assert_eq!(target.host, "x.htb");
    }

    #[test]
    fn what_is_not_a_target() {
        for text in [
            "10.10.10.256",
            "10.10.10.0/33",
            "10.0.0.9-10.0.0.1",
            "1.2.3.9-4",
        ] {
            assert_eq!(Target::parse(text), Err(Bad::Address), "{text}");
        }
        for text in [
            "",
            "a b",
            "-x",
            "http://",
            "x.htb:70000",
            "a..b",
            "123",
            "x;id",
        ] {
            assert_eq!(Target::parse(text), Err(Bad::Name), "{text}");
        }
    }

    #[test]
    fn the_scope() {
        let rules = Rules::new(&[
            "10.10.11.0/24",
            "!10.10.11.1",
            "*.olmeca.htb",
            "olmeca.htb",
            "10.20.0.5-10.20.0.9",
            "dead:beef::/64",
            "sin DoS, de 9 a 18 h",
            "noche",
        ]);
        let cases = [
            ("10.10.11.42", Scope::In),
            ("10.10.11.0/25", Scope::In),
            ("10.10.11.1", Scope::Out),
            ("10.10.12.42", Scope::Out),
            ("10.10.10.0/23", Scope::Out),
            ("10.10.11.*", Scope::In),
            ("10.20.0.9", Scope::In),
            ("10.20.0.10", Scope::Out),
            ("portal.olmeca.htb", Scope::In),
            ("PORTAL.olmeca.htb", Scope::In),
            ("olmeca.htb", Scope::In),
            ("noolmeca.htb", Scope::Out),
            ("https://a.b.olmeca.htb/x", Scope::In),
            ("dead:beef::7", Scope::In),
            ("dead:beee::7", Scope::Out),
        ];
        for (text, wanted) in cases {
            let place = Target::parse(text).unwrap().place;
            assert_eq!(rules.check(&place), wanted, "{text}");
        }
        // Names say nothing of addresses, and a note says nothing at all.
        let names = Rules::new(&["*.olmeca.htb"]);
        let place = Target::parse("10.10.11.42").unwrap().place;
        assert_eq!(names.check(&place), Scope::Unknown);
        assert_eq!(Rules::new(&["de noche"]).check(&place), Scope::Unknown);
        assert_eq!(Rules::new::<&str>(&[]).check(&place), Scope::Unknown);
    }
}
