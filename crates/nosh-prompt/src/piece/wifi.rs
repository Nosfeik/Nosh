//! The wireless network: how strong it is, where the kernel writes it in a
//! file; if not, by which interface one is in it. Its name is in no file that
//! anybody can read.

use super::{Around, Cost, Does, Group, Icon, Kind, Opt, Said, State, Takes, Tones};
use nosh_config::Token;
use std::path::Path;

pub const KIND: Kind = Kind {
    title: ["Wi-Fi", "Wi-Fi"],
    group: Group::System,
    cost: Cost::File,
    does: Does::Find(find),
    icon: Icon::new("\u{f1eb}").plain("wifi", "wifi").needed(),
    tones: Tones::new(Token::Dim),
    turn: 6,
    row: Some(6),
    options: &[
        Opt::new("low", ["Baja (%)", "Low (%)"], Takes::Number(100), "40"),
        Opt::new(
            "critical",
            ["Grave (%)", "Critical (%)"],
            Takes::Number(100),
            "20",
        ),
    ],
    sample: "72%",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let text = std::fs::read_to_string("/proc/net/wireless").unwrap_or_default();
    match strength(&text) {
        Some(percent) => {
            let state = if percent <= around.number("critical") {
                State::Wrong
            } else if percent <= around.number("low") {
                State::Attention
            } else {
                State::Normal
            };
            Some(Said::new(format!("{percent}%")).state(state))
        }
        None => connected(Path::new("/sys/class/net")).map(Said::new),
    }
}

/// `wlan0: 0000   58.  -52.  -256 ...`: state, quality and level. The new
/// drivers no longer write here.
fn strength(text: &str) -> Option<u32> {
    let one = |line: &str| {
        let mut numbers = line.split_once(':')?.1.split_whitespace().skip(1);
        let mut next = || numbers.next()?.trim_end_matches('.').parse::<f64>().ok();
        let (quality, level) = (next()?, next()?);
        Some(if level < 0.0 {
            // From -100 dBm, nothing, to -50, all there is.
            ((level + 100.0) * 2.0).clamp(0.0, 100.0) as u32
        } else {
            (quality / 70.0 * 100.0).clamp(0.0, 100.0) as u32
        })
    };
    text.lines().skip(2).filter_map(one).max()
}

/// The first wireless interface that is up.
fn connected(folder: &Path) -> Option<String> {
    let mut all = std::fs::read_dir(folder).ok()?.flatten();
    all.find_map(|one| {
        let path = one.path();
        let up = || std::fs::read_to_string(path.join("operstate")).is_ok_and(|s| s.trim() == "up");
        (path.join("phy80211").exists() && up())
            .then(|| one.file_name().to_string_lossy().into_owned())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "Inter-| sta-|   Quality        |   Discarded packets\n \
        face | tus | link level noise |  nwid  crypt   frag\n";

    #[test]
    fn as_strong_as_the_kernel_says() {
        let at = |line: &str| strength(&format!("{HEAD}{line}"));
        assert_eq!(at(""), None);
        assert_eq!(
            at(" wlan0: 0000   58.  -64.  -256        0      0\n"),
            Some(72)
        );
        assert_eq!(
            at(" wlan0: 0000   70.  -30.  -256        0      0\n"),
            Some(100)
        );
        assert_eq!(
            at(" wlan0: 0000   35.   40.  -256        0      0\n"),
            Some(50)
        );
    }

    #[test]
    fn or_only_which_one() {
        let dir = std::env::temp_dir().join(format!("nosh-wifi-{}", std::process::id()));
        for folder in ["eth0", "wlan0/phy80211", "wlan1/phy80211"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
        }
        let write = |file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
        write("eth0/operstate", "up\n");
        write("wlan0/operstate", "down\n");
        write("wlan1/operstate", "dormant\n");
        assert_eq!(connected(&dir), None);
        write("wlan1/operstate", "up\n");
        assert_eq!(connected(&dir).as_deref(), Some("wlan1"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
