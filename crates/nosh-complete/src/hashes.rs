//! The modes of hashcat that fit a hash, by how it is written.

use nosh_spec::table;

/// The most likely first. `line` is a hash, or a line of a file of them, with
/// its user or without.
pub fn modes(line: &str) -> Vec<&'static str> {
    let line = line.trim();
    let fields: Vec<&str> = line.split(':').collect();
    let hex =
        |text: &str, size: usize| text.len() == size && text.bytes().all(|b| b.is_ascii_hexdigit());
    // `user:500:LM:NT:::`, as secretsdump writes it.
    if let [_, id, lm, nt, ..] = fields.as_slice()
        && id.bytes().all(|b| b.is_ascii_digit())
        && hex(lm, 32)
        && hex(nt, 32)
    {
        return vec!["1000"];
    }
    // `user::DOMAIN:...`, as Responder does.
    if let [_, "", _, third, fourth, ..] = fields.as_slice() {
        if hex(third, 16) && hex(fourth, 32) {
            return vec!["5600"];
        }
        if hex(third, 48) && hex(fourth, 48) {
            return vec!["5500"];
        }
    }
    let mut found = Vec::new();
    // Whole, or after the user.
    let after = line.split_once(':').map_or("", |(_, rest)| rest);
    for hash in [line, after] {
        let signed = table("hashcat-modos").iter().filter(|mode| {
            !mode.signature.is_empty() && !mode.deprecated && hash.starts_with(mode.signature)
        });
        found.extend(signed.map(|mode| mode.value));
        let bare = hash.split(':').next().unwrap_or_default();
        found.extend(match bare.len() {
            32 if hex(bare, 32) => &["0", "1000"][..],
            40 if hex(bare, 40) => &["100"],
            64 if hex(bare, 64) => &["1400"],
            128 if hex(bare, 128) => &["1700"],
            _ => &[],
        });
        if !found.is_empty() {
            break;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::modes;

    #[test]
    fn by_how_it_is_written() {
        let nt = "8846f7eaee8fb117ad06bdd830b7586c";
        assert_eq!(modes(nt), ["0", "1000"]);
        let dump = format!("CORP\\admin:500:aad3b435b51404eeaad3b435b51404ee:{nt}:::");
        assert_eq!(modes(&dump), ["1000"]);
        let relay = format!("admin::CORP:1122334455667788:{nt}:0101000000");
        assert_eq!(modes(&relay), ["5600"]);
        assert_eq!(modes("$krb5tgs$23$*svc$CORP$x*$a$b")[0], "13100");
        assert!(modes("root:$6$salt$hash:19000:0:99999:7:::").contains(&"1800"));
        assert!(modes("hello").is_empty());
        assert!(modes("").is_empty());
    }
}
