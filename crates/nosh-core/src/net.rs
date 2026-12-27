//! The addresses of this machine, asked to the kernel: nothing goes out.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

const TRUST: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Interface {
    pub name: String,
    pub address: IpAddr,
}

#[derive(Default)]
pub struct Net {
    known: Mutex<Option<(Instant, Vec<Interface>)>>,
}

impl Net {
    /// The interfaces that are up and have an address.
    pub fn interfaces(&self) -> Vec<Interface> {
        let mut known = self.known.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((when, list)) = &*known
            && when.elapsed() < TRUST
        {
            return list.clone();
        }
        let list = ask();
        *known = Some((Instant::now(), list.clone()));
        list
    }

    /// The kernel said that something changed: ask again next time.
    pub fn forget(&self) {
        *self.known.lock().unwrap_or_else(PoisonError::into_inner) = None;
    }

    /// Whether an address is one of this machine.
    pub fn is_mine(&self, address: IpAddr) -> bool {
        address.is_loopback() || self.interfaces().iter().any(|i| i.address == address)
    }

    /// The first tunnel with an IPv4 address: the VPN of a lab, nearly always.
    pub fn tunnel(&self) -> Option<Interface> {
        self.interfaces().into_iter().find(Interface::is_tunnel)
    }
}

impl Interface {
    /// Whether it is a tunnel with an IPv4 address.
    pub fn is_tunnel(&self) -> bool {
        self.rank().is_some()
    }

    /// Which tunnel goes first when nothing else says it: the one of a lab,
    /// nearly always `tun0`, before the ones that are always up. `None`: it is
    /// not a tunnel.
    pub fn rank(&self) -> Option<usize> {
        let IpAddr::V4(address) = self.address else {
            return None;
        };
        if address.is_link_local() {
            return None;
        }
        // `tun` and a number: `tunl0` is something of the kernel's.
        let kind = self.name.trim_end_matches(|c: char| c.is_ascii_digit());
        if let Some(at) = USUAL.iter().position(|k| *k == kind) {
            return Some(at);
        }
        let named = CLIENTS.iter().any(|name| self.name.starts_with(name));
        // Whatever its name is, the kernel knows what made it.
        let made = || {
            let device = Path::new("/sys/class/net").join(&self.name);
            device.join("tun_flags").exists()
                || std::fs::read_to_string(device.join("uevent"))
                    .is_ok_and(|text| text.lines().any(|l| l == "DEVTYPE=wireguard"))
        };
        (named || made()).then_some(USUAL.len())
    }
}

const USUAL: &[&str] = &["tun", "tap", "wg", "ppp"];
/// The names some clients give to theirs.
const CLIENTS: &[&str] = &[
    "nordlynx",
    "nordtun",
    "proton",
    "mullvad",
    "tailscale",
    "zt",
    "cscotun",
    "gpd",
    "fctvpn",
    "ipsec",
    "vpn",
    "outline-tun",
    "CloudflareWARP",
    "snx",
];

fn ask() -> Vec<Interface> {
    let mut first: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: `first` is a valid place for the list the call makes.
    if unsafe { libc::getifaddrs(&raw mut first) } != 0 {
        return Vec::new();
    }
    let mut list = Vec::new();
    let mut at = first;
    while !at.is_null() {
        // SAFETY: `at` comes from the list, which lives until `freeifaddrs`.
        let entry = unsafe { &*at };
        at = entry.ifa_next;
        if entry.ifa_addr.is_null() || entry.ifa_flags & libc::IFF_UP as u32 == 0 {
            continue;
        }
        // SAFETY: the address is not null, and its family says which struct
        // it really is.
        let address = unsafe {
            match i32::from((*entry.ifa_addr).sa_family) {
                libc::AF_INET => {
                    let v4 = &*entry.ifa_addr.cast::<libc::sockaddr_in>();
                    IpAddr::V4(Ipv4Addr::from(u32::from_be(v4.sin_addr.s_addr)))
                }
                libc::AF_INET6 => {
                    let v6 = &*entry.ifa_addr.cast::<libc::sockaddr_in6>();
                    IpAddr::V6(Ipv6Addr::from(v6.sin6_addr.s6_addr))
                }
                _ => continue,
            }
        };
        // SAFETY: the name is a C string of the same list.
        let name = unsafe { std::ffi::CStr::from_ptr(entry.ifa_name) };
        list.push(Interface {
            name: name.to_string_lossy().into_owned(),
            address,
        });
    }
    // SAFETY: the list was made by `getifaddrs` and nothing points to it now.
    unsafe { libc::freeifaddrs(first) };
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_ones_are_tunnels() {
        let rank = |name: &str, address: &str| {
            let address = address.parse().unwrap();
            let name = name.to_owned();
            Interface { name, address }.rank()
        };
        assert_eq!(rank("tun0", "10.10.14.7"), Some(0));
        assert_eq!(rank("wg0", "10.8.0.2"), Some(2));
        for name in ["nordlynx", "proton0", "tailscale0", "gpd0"] {
            assert_eq!(rank(name, "10.2.0.2"), Some(4), "{name}");
        }
        for (name, address) in [
            ("tun0", "fe80::1"),
            ("tun0", "169.254.3.1"),
            ("tunl0", "10.0.0.1"),
            ("nosh-none0", "192.168.1.60"),
            ("docker0", "172.17.0.1"),
        ] {
            assert_eq!(rank(name, address), None, "{name}");
        }
    }

    #[test]
    fn this_machine_is_mine_and_others_are_not() {
        let net = Net::default();
        assert!(net.is_mine(IpAddr::V4(Ipv4Addr::LOCALHOST)));
        assert!(!net.is_mine(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1))));
        for interface in net.interfaces() {
            assert!(net.is_mine(interface.address));
        }
    }
}
