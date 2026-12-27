//! Hashes, told apart by their shape.

use super::{Mark, Subject};
use crate::regions::Kind;
use nosh_spec::ValueKind;

/// How a hash that says what it is begins, and its kind. The longer of two
/// goes first.
const PREFIXES: &[(&str, Kind)] = &[
    ("$2a$", "hash.bcrypt"),
    ("$2b$", "hash.bcrypt"),
    ("$2x$", "hash.bcrypt"),
    ("$2y$", "hash.bcrypt"),
    ("$1$", "hash.md5crypt"),
    ("$5$", "hash.sha256crypt"),
    ("$6$", "hash.sha512crypt"),
    ("$7$", "hash.scrypt"),
    ("$y$", "hash.yescrypt"),
    ("$8$", "hash.cisco8"),
    ("$9$", "hash.cisco9"),
    ("$apr1$", "hash.apr1"),
    ("$argon2", "hash.argon2"),
    ("$P$", "hash.phpass"),
    ("$H$", "hash.phpass"),
    ("$S$", "hash.drupal7"),
    ("$krb5tgs$", "hash.krb5tgs"),
    ("$krb5asrep$", "hash.krb5asrep"),
    ("$krb5pa$", "hash.krb5pa"),
    ("$DCC2$", "hash.dcc2"),
    ("$ml$", "hash.macos"),
    ("$keepass$", "hash.keepass"),
    ("$zip2$", "hash.zip"),
    ("$pkzip2$", "hash.zip"),
    ("$pkzip$", "hash.zip"),
    ("$rar5$", "hash.rar"),
    ("$RAR3$", "hash.rar"),
    ("$7z$", "hash.7z"),
    ("$oldoffice$", "hash.office"),
    ("$office$", "hash.office"),
    ("$pdf$", "hash.pdf"),
    ("$odf$", "hash.odf"),
    ("$bitlocker$", "hash.bitlocker"),
    ("$sshng$", "hash.ssh"),
    ("$ssh2$", "hash.ssh"),
    ("$ansible$", "hash.ansible"),
    ("$ecryptfs$", "hash.ecryptfs"),
    ("$pbkdf2-sha256$", "hash.pbkdf2"),
    ("$pbkdf2-sha512$", "hash.pbkdf2"),
    ("$pbkdf2$", "hash.pbkdf2"),
    ("$NETNTLMv2$", "hash.netntlm"),
    ("$NETNTLM$", "hash.netntlm"),
    ("$NT$", "hash.ntlm"),
    ("$LM$", "hash.lm"),
    ("$mskrb5$", "hash.krb5pa"),
    ("$mysqlna$", "hash.mysql"),
    ("$postgres$", "hash.postgres"),
    ("$bitcoin$", "hash.wallet"),
    ("$ethereum$", "hash.wallet"),
    ("$metamask$", "hash.wallet"),
    ("$sha1$", "hash.sha1crypt"),
    ("pbkdf2_sha256$", "hash.pbkdf2"),
    ("pbkdf2_sha1$", "hash.pbkdf2"),
    ("SCRAM-SHA-256$", "hash.postgres"),
    ("{SSHA512}", "hash.ssha"),
    ("{SSHA256}", "hash.ssha"),
    ("{SSHA}", "hash.ssha"),
    ("{SHA}", "hash.ssha"),
    ("{SMD5}", "hash.smd5"),
    ("{MD5}", "hash.smd5"),
    ("WPA*01*", "hash.wpa"),
    ("WPA*02*", "hash.wpa"),
    ("0x0100", "hash.mssql"),
    ("0x0200", "hash.mssql"),
];

/// What hashcat's `-m` and john's `--format` say of a hash of 32 digits.
const FORMATS: &[(&str, Kind)] = &[
    ("0", "hash.md5"),
    ("900", "hash.md4"),
    ("1000", "hash.nt"),
    ("3000", "hash.lm"),
    ("nt", "hash.nt"),
    ("ntlm", "hash.nt"),
    ("lm", "hash.lm"),
    ("raw-md5", "hash.md5"),
    ("raw-md4", "hash.md4"),
    ("mscash", "hash.dcc"),
    ("1100", "hash.dcc"),
];

pub fn format(name: &str) -> Option<Kind> {
    let name = name.to_ascii_lowercase();
    FORMATS.iter().find(|(n, _)| *n == name).map(|(_, k)| *k)
}

/// The LM half when there is no LM: it says nothing.
const EMPTY_LM: &str = "aad3b435b51404eeaad3b435b51404ee";

pub fn classify(subject: &Subject<'_>) -> Option<Vec<Mark>> {
    let text = subject.text;
    // Below it there is nothing to tell a hash from a word.
    if text.len() < 13 || text.contains([' ', '\n']) {
        return None;
    }
    if let Some((prefix, kind)) = PREFIXES.iter().find(|(p, _)| text.starts_with(p))
        && !(prefix.starts_with("0x") && text.len() < 54)
    {
        return Some(named(text, prefix, kind));
    }
    if let Some(prefix) = other(text) {
        return Some(named(text, prefix, "hash.other"));
    }
    // Nobody types an NT hash after `nxc -H` for its MD5.
    let nt = subject.kind == "nthash"
        || (subject.hint == ValueKind::Hash && !matches!(subject.tool, "hashcat" | "john"));
    let short = subject
        .digest
        .unwrap_or(if nt { "hash.nt" } else { "hash.md5" });
    if let Some(kind) = digest(text, short) {
        return subject.whole(kind);
    }
    colons(text, short)
}

/// The kind of a bare digest, by its length. MD5, NT and MD4 look the same:
/// for 32 digits it is what `short` says.
fn digest(text: &str, short: Kind) -> Option<Kind> {
    if !hex(text) {
        // MySQL since 4.1, and PostgreSQL.
        return match text.len() {
            41 if text.starts_with('*') && hex(&text[1..]) => Some("hash.mysql"),
            35 if text.starts_with("md5") && hex(&text[3..]) => Some("hash.postgres"),
            _ => None,
        };
    }
    match text.len() {
        32 => Some(short),
        40 => Some("hash.sha1"),
        56 => Some("hash.sha224"),
        64 => Some("hash.sha256"),
        96 => Some("hash.sha384"),
        128 => Some("hash.sha512"),
        _ => None,
    }
}

/// `$name$...`, as hashcat and john write most of them. The rest has to look
/// like data, or `'$foo$bar'` would be one.
fn other(text: &str) -> Option<&str> {
    let name = text.strip_prefix('$')?.split('$').next()?;
    let end = name.len() + 2;
    let good = (2..=24).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b));
    let rest = text.get(end..)?;
    let data = rest.len() >= 24 && rest.bytes().filter(u8::is_ascii_digit).count() >= 6;
    (good && data).then(|| &text[..end])
}

fn hex(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `$krb5tgs$23$*user$realm$spn*$...`: what it is, whose it is, and the rest.
fn named(text: &str, prefix: &str, kind: Kind) -> Vec<Mark> {
    // The parameters are part of what it is: `$2b$12$`, `$krb5tgs$23$`.
    let mut end = prefix.len();
    while prefix.starts_with('$')
        && let Some((number, _)) = text[end..].split_once('$')
        && !number.is_empty()
        && number.len() <= 3
        && number.bytes().all(|b| b.is_ascii_digit())
    {
        end += number.len() + 1;
    }
    let mut marks = vec![
        Mark::new(0, text.len(), kind),
        Mark::new(0, end, "hash.type"),
    ];
    let rest = &text[end..];
    if prefix.starts_with("$krb5") {
        // TGS: `*user$realm$spn*$`, AS-REP: `user@realm:`
        let star = usize::from(rest.starts_with('*'));
        let (user, sign) = match rest.find(['$', '@']) {
            Some(at) if at > star => (star, at),
            _ => return marks,
        };
        let realm = sign + 1;
        let stop = rest[realm..].find(['$', ':', '*']).unwrap_or(0);
        if stop > 0 {
            marks.push(Mark::new(end + user, end + sign, "user"));
            marks.push(Mark::new(end + realm, end + realm + stop, "domain"));
        }
    }
    marks
}

/// The ones made of several fields: `LM:NT`, a line of `secretsdump`, NetNTLM
/// as Responder writes it, `user:hash`, and `hash:password` once it is cracked.
fn colons(text: &str, short: Kind) -> Option<Vec<Mark>> {
    // Seven is a line of `secretsdump`; NetNTLM has six.
    if !text.contains(':') || text.matches(':').count() > 8 {
        return None;
    }
    let fields: Vec<&str> = text.split(':').collect();
    let start = |n: usize| fields[..n].iter().map(|f| f.len() + 1).sum::<usize>();
    let field = |n: usize, kind: Kind| Mark::new(start(n), start(n) + fields[n].len(), kind);
    let is = |n: usize, length: usize| fields.get(n).is_some_and(|f| f.len() == length && hex(f));
    let pair = |n: usize| {
        let lm = if fields[n].eq_ignore_ascii_case(EMPTY_LM) {
            "hash.lm.empty"
        } else {
            "hash.lm"
        };
        [
            Mark::new(start(n), start(n + 1), lm),
            field(n + 1, "hash.nt"),
        ]
    };
    match fields.len() {
        // `:NT` is what some tools take.
        2 if (is(0, 32) || fields[0].is_empty()) && is(1, 32) => Some(pair(0).to_vec()),
        2 if digest(fields[0], short).is_some() => Some(vec![
            field(0, digest(fields[0], short)?),
            Mark::new(start(1) - 1, text.len(), "secret"),
        ]),
        2 if digest(fields[1], short).is_some() && !fields[0].contains('/') => Some(vec![
            field(0, "user"),
            Mark::new(start(1) - 1, start(1), "user.sign"),
            field(1, digest(fields[1], short)?),
        ]),
        // user:rid:LM:NT:::
        4.. if is(2, 32) && is(3, 32) => {
            let mut marks = vec![field(0, "user"), field(1, "number")];
            marks.extend(pair(2));
            Some(marks)
        }
        // user::domain:challenge:proof:blob, or user::domain:LM:NT:challenge
        6 if fields[1].is_empty()
            && ((is(3, 16) && is(4, 32) && hex(fields[5]))
                || (is(3, 48) && is(4, 48) && is(5, 16))) =>
        {
            Some(vec![
                field(0, "user"),
                field(2, "domain"),
                Mark::new(start(3), text.len(), "hash.netntlm"),
            ])
        }
        _ => None,
    }
}
