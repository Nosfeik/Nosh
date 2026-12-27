//! Hosts: IPv4 and IPv6, networks, ranges, names; with user, password, port
//! or path around them. Lists of them, separated by commas.

use super::{Mark, Subject, add};
use nosh_line::HOLE;
use nosh_spec::ValueKind;
use std::net::Ipv6Addr;

/// What a host's name can end in to be one without other proof. The first
/// ones are those of labs and inner networks. Not all there are: `email`,
/// `services` or `network` are more often a setting or a file than a host.
const ENDINGS: &[&str] = &[
    "htb", "thm", "vl", "local", "lan", "corp", "internal", "intranet", "home", "arpa", "test",
    "offsec", "onion", "com", "net", "org", "edu", "gov", "mil", "int", "info", "biz", "app",
    "dev", "cloud", "online", "site", "xyz", "tech", "store", "shop", "blog", "website", "agency",
    "digital", "academy", "bank",
];

/// The endings of countries.
const COUNTRIES: &str = "ac ad ae af ag ai al am ao ar as at au aw ax az ba bb bd be bf bg bh bi bj \
bm bn bo br bs bt bw by bz ca cc cd cf cg ch ci ck cl cm cn co cr cu cv cw cx cy cz de dj dk dm do \
dz ec ee eg er es et eu fi fj fk fm fo fr ga gd ge gf gg gh gi gl gm gn gp gq gr gs gt gu gw gy hk \
hm hn hr ht hu id ie il im in io iq ir is it je jm jo jp ke kg kh ki km kn kp kr kw ky kz la lb lc \
li lk lr ls lt lu lv ly ma mc md me mg mh mk ml mm mn mo mp mq mr ms mt mu mv mw mx my mz na nc ne \
nf ng ni nl no np nr nu nz om pa pe pf pg ph pk pl pm pn pr ps pt pw py qa re ro rs ru rw sa sb sc \
sd se sg sh si sk sl sm sn so sr ss st su sv sx sy sz tc td tf tg th tj tk tl tm tn to tr tt tv tw \
tz ua ug uk us uy uz va vc ve vg vi vn vu wf ws ye yt za zm zw";

/// Countries that are also the endings of files: `scan.sh`, `notes.md`,
/// `poc.py`, `main.tf`, `Makefile.am`.
const FILES: &[&str] = &[
    "ac", "ai", "am", "as", "bz", "cc", "cl", "do", "gz", "id", "in", "la", "md", "mk", "ml", "ms",
    "ph", "pl", "pm", "ps", "py", "rs", "sh", "so", "st", "tf",
];

/// `cifs/dc01.corp.local`, as Kerberos names a service.
const SERVICES: &[&str] = &[
    "cifs",
    "dns",
    "exchangemdb",
    "ftp",
    "gc",
    "host",
    "http",
    "https",
    "imap",
    "krbtgt",
    "ldap",
    "ldaps",
    "mssqlsvc",
    "nfs",
    "oracle",
    "pop",
    "restrictedkrbhost",
    "rpcss",
    "smtp",
    "termsrv",
    "time",
    "vnc",
    "wsman",
];

pub fn address(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    if !subject.text.contains(['.', ':']) {
        return None;
    }
    let mut marks = list(subject.text, &|item| endpoint(item, &ip))?;
    // Where the target calls back to is mine, even with the VPN down.
    if subject.kind == "lhost" {
        for mark in marks.iter_mut().filter(|m| m.kind == "ip") {
            mark.kind = "ip.mine";
        }
    }
    mine(subject, subject.text, &mut marks);
    Some(marks)
}

/// `tun0`: a network interface that this machine has.
pub fn interface(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    let looks = text.len() < 16
        && text.starts_with(|c: char| c.is_ascii_alphabetic())
        && text.ends_with(|c: char| c.is_ascii_digit());
    ((looks || subject.kind == "interface") && subject.world.is_interface(text))
        .then(|| subject.whole("interface"))?
}

/// `cifs/dc01.corp.local`, `MSSQLSvc/sql.corp.local:1433`
pub fn service(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    let (service, host) = text.split_once('/')?;
    if service.is_empty() || service.len() > 20 || service.contains(['.', ':']) {
        return None;
    }
    let known = SERVICES
        .binary_search(&service.to_ascii_lowercase().as_str())
        .is_ok();
    let wanted = subject.kind == "spn";
    if !(known || wanted) || host.is_empty() {
        return None;
    }
    let bare = &host[..host_end(host)];
    if !(name(bare, wanted) || ip(bare).is_some()) {
        return None;
    }
    let at = service.len() + 1;
    let mut marks = vec![Mark::new(at - 1, at, "url.sign")];
    let kinds = ip(bare).unwrap_or_else(|| vec![Mark::new(0, bare.len(), "domain")]);
    add(&mut marks, at, kinds);
    add(&mut marks, at + bare.len(), after(&host[bare.len()..]));
    Some(marks)
}

/// The addresses of this machine are not theirs, nor are their ports.
pub fn mine(subject: &Subject<'_>, text: &str, marks: &mut [Mark]) {
    let mut own = false;
    for mark in marks {
        match mark.kind {
            "ip" => {
                let address = text[mark.start..mark.end].trim_matches(['[', ']']);
                let address = address.split('%').next().unwrap_or(address);
                own = address
                    .parse()
                    .is_ok_and(|address| subject.world.is_mine(address));
                if own {
                    mark.kind = "ip.mine";
                }
            }
            "ip.mine" => own = true,
            "port" | "port.sign" if own => mark.kind = "port.mine",
            "url.sign" | "port.sign" => {}
            _ => own = false,
        }
    }
}

/// `/dev/tcp/10.10.14.3/4444`, as bash has it.
pub fn device(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    let rest = ["/dev/tcp/", "/dev/udp/"]
        .iter()
        .find_map(|p| text.strip_prefix(p))?;
    let from = text.len() - rest.len();
    let (host, port) = rest.split_once('/').unwrap_or((rest, ""));
    let mut marks = vec![Mark::new(0, from, "url.scheme")];
    let end = from + host.len();
    let known = ip(host).unwrap_or_else(|| vec![Mark::new(0, host.len(), "domain")]);
    marks.extend(known.into_iter().map(|m| m.moved(from)));
    if end < text.len() {
        marks.push(Mark::new(end, end + 1, "url.sign"));
        marks.push(Mark::new(end + 1, text.len(), super::ports::kind(port)));
    }
    mine(subject, text, &mut marks);
    Some(marks)
}

pub fn domain(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let wanted = matches!(subject.hint, ValueKind::Host | ValueKind::Url);
    if !(wanted || subject.text.contains('.')) {
        return None;
    }
    list(subject.text, &|item| {
        endpoint(item, &|text| {
            name(text, wanted).then(|| vec![Mark::new(0, text.len(), "domain")])
        })
    })
}

/// `aa:bb:cc:dd:ee:ff`, `aa-bb-cc-dd-ee-ff`, `aabb.ccdd.eeff`
pub fn mac(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    let (sign, count, size) = match (text.len(), text.as_bytes().get(2)) {
        (17, Some(sign @ (b':' | b'-'))) => (char::from(*sign), 6, 2),
        (14, _) => ('.', 3, 4),
        _ => return None,
    };
    let good = |p: &str| p.len() == size && p.bytes().all(|b| b.is_ascii_hexdigit());
    (text.split(sign).count() == count && text.split(sign).all(good))
        .then(|| subject.whole("mac"))?
}

/// Every piece between commas has to be one; the last may be empty while the
/// next is being typed. After a port there can be more of them:
/// `10.0.0.5:22,80,8000-8100`.
fn list(text: &str, one: &dyn Fn(&str) -> Option<Vec<Mark>>) -> Option<Vec<Mark>> {
    let mut marks: Vec<Mark> = Vec::new();
    let mut at = 0;
    for piece in text.split(',') {
        let last = at + piece.len() == text.len();
        let ports = marks.last().is_some_and(|m| m.kind.starts_with("port"))
            && piece.bytes().all(|b| b.is_ascii_digit() || b == b'-')
            && !piece.is_empty();
        if at > 0 {
            let sign = if ports { "port.sign" } else { "url.sign" };
            marks.push(Mark::new(at - 1, at, sign));
        }
        if ports {
            add(&mut marks, at, super::ports::list(piece)?);
        } else if !(piece.is_empty() && last && at > 0) {
            add(&mut marks, at, one(piece)?);
        }
        at += piece.len() + 1;
    }
    Some(marks)
}

type Host<'a> = &'a dyn Fn(&str) -> Option<Vec<Mark>>;

/// `[[domain/]user[:password]@]host[:port|:path|/path]`
fn endpoint(text: &str, host: Host<'_>) -> Option<Vec<Mark>> {
    let mut marks = Vec::new();
    let mut from = 0;
    // A password can hold an `@`: the last one counts.
    if let Some(at) = text.rfind('@') {
        // Nothing after it yet: `user@` is on its way to be one.
        let user = &text[..at];
        if user.is_empty() || user.contains(char::is_whitespace) {
            return None;
        }
        marks.extend(who(user));
        marks.push(Mark::new(at, at + 1, "user.sign"));
        from = at + 1;
    }
    let rest = &text[from..];
    let end = host_end(rest);
    marks.extend(host(&rest[..end])?.into_iter().map(|m| m.moved(from)));
    marks.extend(after(&rest[end..]).into_iter().map(|m| m.moved(from + end)));
    Some(marks)
}

/// `user`, `user:password`, `domain/user:password`, `domain\user`
pub fn who(text: &str) -> Vec<Mark> {
    let mut marks = Vec::new();
    let end = text.find(':').unwrap_or(text.len());
    let user = text[..end].rfind(['/', '\\']).map_or(0, |i| i + 1);
    if user > 0 {
        marks.push(Mark::new(0, user - 1, "domain"));
        marks.push(Mark::new(user - 1, user, "user.sign"));
    }
    marks.push(Mark::new(user, end, "user"));
    // The `:` goes with the password: together they are the piece that fades.
    if end < text.len() {
        marks.push(Mark::new(end, text.len(), "secret"));
    }
    marks
}

/// Where the host stops: at the port, the path, or the end.
pub fn host_end(text: &str) -> usize {
    if text.starts_with('[') {
        return text.find(']').map_or(text.len(), |i| i + 1);
    }
    // Two colons or more, and it is an IPv6 address without brackets.
    let bare = text.split('/').next().unwrap_or_default();
    let six = bare.matches(':').count() > 1;
    text.find(|c| c == '/' || (c == ':' && !six))
        .unwrap_or(text.len())
}

/// What follows a host: `/24`, `:443`, `:/tmp`, `/path`.
pub fn after(text: &str) -> Vec<Mark> {
    let mut marks = Vec::new();
    let mut at = 0;
    if let Some(rest) = text.strip_prefix(':') {
        let length = rest.find('/').unwrap_or(rest.len());
        let port = &rest[..length];
        let numbers = port.bytes().all(|b| b.is_ascii_digit() || b == b'-');
        let path = port.is_empty() && !rest.is_empty();
        if port.chars().eq([HOLE]) || (numbers && !port.starts_with('-') && !path) {
            marks.push(Mark::new(0, 1, "port.sign"));
            if numbers && !port.is_empty() {
                add(&mut marks, 1, super::ports::list(port).unwrap_or_default());
            }
            at = 1 + length;
        } else {
            // `host:file`, as in scp
            marks.push(Mark::new(0, 1, "url.sign"));
            at = 1;
        }
    }
    if at < text.len() {
        let mask = &text[at..];
        let digits = mask.strip_prefix('/').unwrap_or_default();
        let network = at == 0
            && (1..=3).contains(&digits.len())
            && digits.parse::<u8>().is_ok_and(|m| m <= 128);
        marks.push(Mark::new(
            at,
            text.len(),
            if network { "ip.mask" } else { "url.path" },
        ));
    }
    marks
}

/// An address: `10.10.10.5`, `10.10.10.1-254`, `10.0.0.*`, `10.0.0.1-10.0.0.9`,
/// `::1`, `[fe80::1%tun0]`.
pub fn ip(text: &str) -> Option<Vec<Mark>> {
    if let Some((from, to)) = text.split_once('-')
        && four(from).is_some()
        && four(to).is_some()
    {
        let mut marks = ip(from)?;
        marks.push(Mark::new(from.len(), from.len() + 1, "url.sign"));
        marks.extend(ip(to)?.into_iter().map(|m| m.moved(from.len() + 1)));
        return Some(marks);
    }
    // `10.10.10.{1..254}`
    if let Some((net, last)) = text.split_once(".{")
        && last.len() > 2
        && last.ends_with('}')
        && last[..last.len() - 1]
            .bytes()
            .all(|b| b.is_ascii_digit() || b == b'.' || b == b',')
        && four(&format!("{net}.1")) == Some(true)
    {
        return Some(vec![Mark::new(0, text.len(), "ip")]);
    }
    if let Some(good) = four(text) {
        let kind = if good { "ip" } else { "ip.bad" };
        return Some(vec![Mark::new(0, text.len(), kind)]);
    }
    six(text).then(|| vec![Mark::new(0, text.len(), "ip")])
}

/// Four numbers with dots; `Some(false)` when one is too large.
fn four(text: &str) -> Option<bool> {
    if text.len() > 40 {
        return None;
    }
    let parts: Vec<&str> = text.split('.').collect();
    if parts.len() != 4 {
        return None;
    }
    let mut good = true;
    let mut numbers = 0;
    for part in parts {
        // `10.10.10.{}`, for `xargs` and the fuzzers.
        if matches!(part, "*" | "%" | "{}" | "FUZZ") || part.chars().eq([HOLE]) {
            continue;
        }
        for number in part.split('-') {
            if number.is_empty() || number.len() > 3 || !number.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            good &= number.parse::<u16>().is_ok_and(|n| n < 256);
            numbers += 1;
        }
    }
    (numbers > 1).then_some(good)
}

fn six(text: &str) -> bool {
    if text.len() > 80 || !text.contains(':') {
        return false;
    }
    let inner = text
        .strip_prefix('[')
        .and_then(|t| t.strip_suffix(']'))
        .unwrap_or(text);
    let inner = inner.split('%').next().unwrap_or_default();
    inner.parse::<Ipv6Addr>().is_ok()
}

/// Whether this is the name of a host. `wanted` is when a host is expected
/// here, and then `dc01` is enough.
pub fn name(text: &str, wanted: bool) -> bool {
    let text = text.strip_suffix('.').unwrap_or(text);
    let label = |l: &str| {
        !l.is_empty()
            && l.len() <= 63
            && !l.starts_with('-')
            && !l.ends_with('-')
            && l.chars()
                .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | HOLE))
    };
    // `*.target.htb`
    let plain = text.strip_prefix("*.").unwrap_or(text);
    if text.len() > 253 || !plain.split('.').all(label) {
        return false;
    }
    if wanted {
        return plain.contains(|c: char| c.is_alphabetic() || c == HOLE);
    }
    let labels: Vec<&str> = plain.split('.').collect();
    let Some(ending) = labels.last().filter(|_| labels.len() > 1) else {
        return false;
    };
    let ending = ending.to_ascii_lowercase();
    let country = ending.len() == 2 && COUNTRIES.split(' ').any(|c| c == ending);
    // `www.nic.sh` is a host, `run.sh` and `lib.min.py` are files.
    let file = FILES.contains(&ending.as_str()) && !(labels.len() > 2 && labels[0] == "www");
    (country && !file) || ENDINGS.contains(&ending.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lists_are_in_order() {
        assert!(SERVICES.is_sorted());
        assert!(FILES.is_sorted());
    }
}
