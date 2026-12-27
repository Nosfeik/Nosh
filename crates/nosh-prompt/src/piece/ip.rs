//! The address of this machine in its network: that of the interface by which
//! one goes out, or of the one the settings say. The address of the tunnel is
//! another piece, `vpn`.

use super::{Around, Cost, Does, Group, Icon, Kind, Opt, Said, Takes, Tones};
use nosh_config::Token;
use nosh_config::section::piece::fits;
use nosh_core::net::Interface;
use std::net::IpAddr;

pub const KIND: Kind = Kind {
    title: ["IP local", "Local IP"],
    group: Group::System,
    cost: Cost::File,
    does: Does::Find(find),
    icon: Icon::new("\u{f0317}")
        .before("\u{f816}")
        .plain("ip", "ip")
        .needed(),
    tones: Tones::new(Token::Mine).fill(Token::Path),
    turn: 9,
    row: Some(9),
    word: ["desde", "from"],
    // A name, or a pattern: `wlan*`, `nordlynx`.
    options: &[Opt::new(
        "interface",
        ["Interfaz", "Interface"],
        Takes::Text,
        "auto",
    )],
    sample: "192.168.1.60",
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    let all = around.here.shared.net.interfaces();
    let found = match around.option("interface") {
        "auto" | "" => {
            let routes = std::fs::read_to_string("/proc/net/route").unwrap_or_default();
            outward(&all, &routes)
        }
        pattern => best(all.iter().filter(|i| fits(pattern, &i.name))),
    };
    Some(Said::new(found?.address.to_string()))
}

/// The interface of the default route that costs less; in a network that goes
/// nowhere, the first one that is not of this machine alone.
fn outward<'a>(all: &'a [Interface], routes: &str) -> Option<&'a Interface> {
    let mut ways: Vec<(u32, &str)> = routes
        .lines()
        .skip(1)
        .filter_map(|line| {
            let parts: Vec<&str> = line.split_whitespace().collect();
            // Interface, destination, gateway, flags, counters, metric, mask.
            let (name, to, mask) = (parts.first()?, parts.get(1)?, parts.get(7)?);
            let all = *to == "00000000" && *mask == "00000000";
            all.then(|| {
                (
                    parts.get(6).and_then(|m| m.parse().ok()).unwrap_or(0),
                    *name,
                )
            })
        })
        .collect();
    ways.sort_by_key(|way| way.0);
    let own = || all.iter().filter(|i| !i.is_tunnel());
    let by = |name: &str| best(own().filter(|i| i.name == name));
    ways.iter().find_map(|way| by(way.1)).or_else(|| {
        const INSIDE: &[&str] = &["docker", "br-", "veth", "virbr", "vmnet", "lxc", "podman"];
        best(own().filter(|i| {
            let inside = INSIDE.iter().any(|kind| i.name.starts_with(kind));
            !inside && !i.address.is_loopback() && i.address.is_ipv4()
        }))
    })
}

/// Of the addresses of an interface, the one that others would write.
fn best<'a>(all: impl Iterator<Item = &'a Interface>) -> Option<&'a Interface> {
    all.min_by_key(|i| match i.address {
        IpAddr::V4(_) => 0,
        // Of the cable, not of the network.
        IpAddr::V6(six) if six.is_unicast_link_local() => 2,
        IpAddr::V6(_) => 1,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interface(name: &str, address: &str) -> Interface {
        Interface {
            name: name.to_owned(),
            address: address.parse().unwrap(),
        }
    }

    #[test]
    fn the_one_that_goes_out() {
        let all = [
            interface("lo", "127.0.0.1"),
            interface("docker0", "172.17.0.1"),
            interface("wlan0", "fe80::1"),
            interface("wlan0", "192.168.1.60"),
            interface("eth0", "10.0.0.4"),
            interface("tun0", "10.10.14.7"),
        ];
        const HEAD: &str = "Iface Destination Gateway Flags RefCnt Use Metric Mask MTU\n";
        let route = |lines: &str| {
            let found = outward(&all, &format!("{HEAD}{lines}"));
            found.map(|i| i.address.to_string())
        };
        let wlan = "wlan0 00000000 FE01A8C0 0003 0 0 600 00000000 0\n";
        let eth = "eth0 00000000 0100000A 0003 0 0 100 00000000 0\n";
        let tun = "tun0 00000000 010E0A0A 0003 0 0 50 00000000 0\n";
        // Half of the world is not the default route.
        let half = "wlan0 00000000 010E0A0A 0003 0 0 1 00000080 0\n";
        assert_eq!(route(wlan).as_deref(), Some("192.168.1.60"));
        assert_eq!(
            route(&format!("{wlan}{eth}{half}")).as_deref(),
            Some("10.0.0.4")
        );
        // That one is said by `vpn`.
        assert_eq!(
            route(&format!("{tun}{wlan}")).as_deref(),
            Some("192.168.1.60")
        );
        assert_eq!(route("").as_deref(), Some("192.168.1.60"));
        assert_eq!(outward(&all[..2], HEAD), None);
        let named = |pattern: &str| {
            best(all.iter().filter(|i| fits(pattern, &i.name))).map(|i| i.address.to_string())
        };
        assert_eq!(named("tun*").as_deref(), Some("10.10.14.7"));
        assert_eq!(named("nordlynx"), None);
    }
}
