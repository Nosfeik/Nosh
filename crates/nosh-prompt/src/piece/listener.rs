//! A port waiting for somebody, opened from this terminal: `nc -lvnp 4444 &`,
//! `python -m http.server &`. Only `/proc` is read, and only when some port of
//! this user's is open. One opened with `sudo` cannot be told whose it is.

use super::{Around, Cost, Does, Group, Icon, Kind, Said, Tones};
use nosh_config::Token;
use std::collections::BTreeMap;
use std::os::unix::fs::{FileTypeExt, MetadataExt};
use std::path::Path;
use std::time::Duration;

pub const KIND: Kind = Kind {
    title: ["Puerto en espera", "Listener"],
    group: Group::Work,
    cost: Cost::Slow {
        // The one just opened has to be there with the next Enter.
        trust: Duration::ZERO,
    },
    does: Does::Find(find),
    icon: Icon::new("\u{f2a2}").plain("◉", ""),
    tones: Tones::new(Token::Var),
    turn: 55,
    row: Some(55),
    word: ["esperando en", "waiting on"],
    vars: &["TTY"],
    sample: ":4444",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let device = std::fs::metadata(around.var("TTY")?).ok()?;
    if !device.file_type().is_char_device() {
        return None;
    }
    let terminal = (libc::major(device.rdev()), libc::minor(device.rdev()));
    let proc = Path::new("/proc");
    // SAFETY: it only answers a number.
    let me = unsafe { libc::geteuid() };
    let mut open = BTreeMap::new();
    for name in ["net/tcp", "net/tcp6"] {
        let table = std::fs::read_to_string(proc.join(name)).unwrap_or_default();
        open.extend(listening(&table, me));
    }
    if open.is_empty() {
        return None;
    }
    say(from(proc, terminal, &open))
}

fn say(mut ports: Vec<u16>) -> Option<Said> {
    ports.sort_unstable();
    ports.dedup();
    let more = ports.len().saturating_sub(2);
    let shown: Vec<String> = ports.iter().take(2).map(|p| format!(":{p}")).collect();
    let more = match more {
        0 => String::new(),
        more => format!(" +{more}"),
    };
    let first = shown.first()?.clone();
    Some(Said::new(format!("{}{more}", shown.join(" "))).short(first))
}

/// The sockets of a user in a table of the kernel's that wait for somebody,
/// and their ports.
fn listening(table: &str, user: u32) -> impl Iterator<Item = (u64, u16)> + '_ {
    const LISTEN: &str = "0A";
    table.lines().skip(1).filter_map(move |line| {
        let mut words = line.split_whitespace();
        let local = words.nth(1)?;
        let state = words.nth(1)?;
        let owner: u32 = words.nth(3)?.parse().ok()?;
        let inode = words.nth(1)?.parse().ok()?;
        let port = u16::from_str_radix(local.rsplit_once(':')?.1, 16).ok()?;
        (state == LISTEN && owner == user).then_some((inode, port))
    })
}

/// The ports held by the processes of a terminal.
fn from(proc: &Path, terminal: (u32, u32), open: &BTreeMap<u64, u16>) -> Vec<u16> {
    let mut ports = Vec::new();
    let Ok(all) = std::fs::read_dir(proc) else {
        return ports;
    };
    for process in all.flatten() {
        let name = process.file_name();
        if !name.as_encoded_bytes().iter().all(u8::is_ascii_digit) {
            continue;
        }
        let path = process.path();
        let stat = std::fs::read_to_string(path.join("stat")).unwrap_or_default();
        if of(&stat) != Some(terminal) {
            continue;
        }
        let Ok(files) = std::fs::read_dir(path.join("fd")) else {
            continue;
        };
        for file in files.flatten() {
            let Ok(link) = std::fs::read_link(file.path()) else {
                continue;
            };
            let inode = link.to_str().and_then(|text| {
                let number = text.strip_prefix("socket:[")?.strip_suffix(']')?;
                number.parse::<u64>().ok()
            });
            ports.extend(inode.and_then(|inode| open.get(&inode)));
        }
    }
    ports
}

/// The terminal of a process, from its `stat`. Its name can have anything in
/// it, parentheses too.
fn of(stat: &str) -> Option<(u32, u32)> {
    let (_, rest) = stat.rsplit_once(')')?;
    // state, parent, group, session, terminal.
    let number: u32 = rest.split_whitespace().nth(4)?.parse().ok()?;
    let minor = (number & 0xff) | ((number >> 12) & 0xf_ff00);
    (number != 0).then_some(((number >> 8) & 0xfff, minor))
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: &str = "  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:1F90 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 501 1 0 100 0 0 10 0
   1: 00000000:115C 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 502 1 0 100 0 0 10 0
   2: 00000000:0016 00000000:0000 0A 00000000:00000000 00:00000000 00000000     0        0 503 1 0 100 0 0 10 0
   3: 0100007F:C001 0100007F:1F90 01 00000000:00000000 00:00000000 00000000  1000        0 504 1 0 100 0 0 10 0
";

    #[test]
    fn the_ports_of_a_user() {
        let mine: Vec<_> = listening(TABLE, 1000).collect();
        assert_eq!(mine, [(501, 8080), (502, 4444)]);
        assert_eq!(listening("", 1000).count(), 0);
    }

    #[test]
    fn the_terminal_of_a_process() {
        let stat = "4121 (nc (lab) x) T 4000 4121 4000 34819 4000 1077936128 99";
        assert_eq!(of(stat), Some((136, 3)));
        assert_eq!(of("1 (systemd) S 0 1 1 0 -1 4194560"), None);
        assert_eq!(of("nothing"), None);
    }

    #[test]
    fn only_what_this_terminal_opened() {
        let proc = std::env::temp_dir().join(format!("nosh-listener-{}", std::process::id()));
        for (pid, terminal, inode) in [(10, 34819, 502), (11, 34820, 501), (12, 34819, 999)] {
            let one = proc.join(pid.to_string());
            std::fs::create_dir_all(one.join("fd")).unwrap();
            let stat = format!("{pid} (nc) S 1 {pid} 1 {terminal} 1 0");
            std::fs::write(one.join("stat"), stat).unwrap();
            std::os::unix::fs::symlink(format!("socket:[{inode}]"), one.join("fd/3")).unwrap();
        }
        let open: BTreeMap<u64, u16> = listening(TABLE, 1000).collect();
        assert_eq!(from(&proc, (136, 3), &open), [4444]);
        assert_eq!(from(&proc, (136, 9), &open), []);
        std::fs::remove_dir_all(&proc).unwrap();
    }

    #[test]
    fn a_few_ports() {
        let text = |ports: &[u16]| say(ports.to_vec()).map(|said| said.text);
        assert_eq!(text(&[]), None);
        assert_eq!(text(&[4444, 4444]).as_deref(), Some(":4444"));
        assert_eq!(text(&[8000, 4444]).as_deref(), Some(":4444 :8000"));
        assert_eq!(text(&[8000, 4444, 9001]).as_deref(), Some(":4444 :8000 +1"));
    }
}
