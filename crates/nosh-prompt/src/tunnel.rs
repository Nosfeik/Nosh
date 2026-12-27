//! The VPN: which address the target sees, and the moment it goes.
//!
//! The kernel tells of every change through a netlink socket that a thread
//! sleeps on; nothing is asked now and then.

use crate::facts::Tunnel;
use nosh_core::Shared;
use nosh_core::net::Interface;
use std::collections::HashMap;
use std::io;
use std::net::{IpAddr, SocketAddr, UdpSocket};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

/// Which tunnel each target had, to know when it is missing.
#[derive(Default)]
pub struct Tunnels {
    had: Mutex<HashMap<String, String>>,
}

impl Tunnels {
    /// The tunnel to show in a shell with this target (as it was written), and
    /// how many more there are.
    pub fn state(&self, shared: &Shared, target: Option<&str>) -> (Tunnel, usize) {
        let all = shared.net.interfaces();
        let route = target.and_then(address).and_then(route);
        let tunnel = self.choose(&all, route, target);
        let shown = usize::from(matches!(tunnel, Tunnel::Up(_)));
        let up = all.iter().filter(|i| i.is_tunnel()).count();
        (tunnel, up.saturating_sub(shown))
    }

    /// `route`: the address of this machine from which the target is reached.
    fn choose(&self, all: &[Interface], route: Option<IpAddr>, target: Option<&str>) -> Tunnel {
        let up = |i: &Interface| Tunnel::Up(i.address.to_string());
        let mut had = self.had.lock().unwrap_or_else(PoisonError::into_inner);
        let tunnels = || all.iter().filter(|i| i.is_tunnel());
        let found = tunnels().find(|i| Some(i.address) == route);
        if found.is_none()
            && let Some(name) = target.and_then(|t| had.get(t))
            && !tunnels().any(|i| i.name == *name)
        {
            return Tunnel::Down(name.clone());
        }
        // The same one `$LHOST` has.
        let first = || tunnels().min_by_key(|i| (i.rank(), i.name.clone()));
        let Some(found) = found.or_else(first) else {
            return Tunnel::None;
        };
        if let Some(target) = target
            && had.get(target) != Some(&found.name)
        {
            if had.len() >= 64 {
                had.clear();
            }
            had.insert(target.to_owned(), found.name.clone());
        }
        up(found)
    }
}

/// The address of a target, without asking anybody out of this machine: it is
/// one already, or `/etc/hosts` says it.
fn address(target: &str) -> Option<IpAddr> {
    let host = crate::facts::target(target)?;
    let network = host.split('/').next().unwrap_or(&host);
    if let Ok(address) = network.parse::<IpAddr>() {
        return Some(address);
    }
    let name = network.split(':').next().unwrap_or(network);
    if let Ok(address) = name.parse::<IpAddr>() {
        return Some(address);
    }
    let hosts = std::fs::read_to_string("/etc/hosts").ok()?;
    hosts.lines().find_map(|line| {
        let mut words = line.split('#').next()?.split_whitespace();
        let address = words.next()?.parse().ok()?;
        words
            .any(|w| w.eq_ignore_ascii_case(name))
            .then_some(address)
    })
}

/// From which of our addresses the kernel would talk to that one. Connecting
/// a UDP socket only looks at the routing table: nothing is sent.
fn route(to: IpAddr) -> Option<IpAddr> {
    let any: IpAddr = match to {
        IpAddr::V4(_) => [0, 0, 0, 0].into(),
        IpAddr::V6(_) => [0u16; 8].into(),
    };
    let socket = UdpSocket::bind(SocketAddr::new(any, 0)).ok()?;
    socket.connect(SocketAddr::new(to, 9)).ok()?;
    Some(socket.local_addr().ok()?.ip())
}

/// Calls `changed` when an address, a route or an interface comes or goes.
/// Returns only if the kernel does not let us listen.
pub fn watch(changed: impl Fn()) -> io::Result<()> {
    let socket = listen()?;
    let mut buffer = vec![0u8; 16 * 1024];
    loop {
        if !hear(&socket, &mut buffer, 0)? {
            continue;
        }
        // A VPN comes up in several steps: tell them all together.
        std::thread::sleep(Duration::from_millis(30));
        while hear(&socket, &mut buffer, libc::MSG_DONTWAIT).is_ok() {}
        changed();
    }
}

fn listen() -> io::Result<OwnedFd> {
    // SAFETY: no pointers; the result is checked before it is owned.
    let fd = unsafe {
        libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            libc::NETLINK_ROUTE,
        )
    };
    if fd < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: it was just opened and nobody else owns it.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    // SAFETY: an address of zeros is a valid one.
    let mut address: libc::sockaddr_nl = unsafe { std::mem::zeroed() };
    address.nl_family = libc::AF_NETLINK as libc::sa_family_t;
    address.nl_groups =
        (libc::RTMGRP_LINK | libc::RTMGRP_IPV4_IFADDR | libc::RTMGRP_IPV4_ROUTE) as u32;
    // SAFETY: the address lives through the call and its size is right.
    let bound = unsafe {
        libc::bind(
            fd.as_raw_fd(),
            (&raw const address).cast(),
            size_of::<libc::sockaddr_nl>() as libc::socklen_t,
        )
    };
    if bound != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(fd)
}

/// Waits for the kernel to say something, and whether it matters here.
fn hear(socket: &OwnedFd, buffer: &mut [u8], flags: i32) -> io::Result<bool> {
    // SAFETY: the buffer is as long as said.
    let read = unsafe {
        libc::recv(
            socket.as_raw_fd(),
            buffer.as_mut_ptr().cast(),
            buffer.len(),
            flags,
        )
    };
    if read >= 0 {
        return Ok(matters(&buffer[..read as usize]));
    }
    let error = io::Error::last_os_error();
    match error.raw_os_error() {
        // It had more to say than there was room for: something changed.
        Some(libc::ENOBUFS) => Ok(true),
        Some(libc::EINTR) => Ok(false),
        _ => Err(error),
    }
}

/// Whether one of the messages is about an address, a route, or an interface
/// going up or down. A wireless card talks about itself all the time.
fn matters(mut messages: &[u8]) -> bool {
    let number = |at: &[u8]| at.try_into().map_or(0, u32::from_ne_bytes);
    while messages.len() >= 16 {
        let length = number(&messages[..4]) as usize;
        let kind = u16::from_ne_bytes([messages[4], messages[5]]);
        match kind {
            libc::RTM_NEWADDR
            | libc::RTM_DELADDR
            | libc::RTM_NEWROUTE
            | libc::RTM_DELROUTE
            | libc::RTM_DELLINK => return true,
            // family, type, index, flags and which flags changed.
            libc::RTM_NEWLINK => {
                let changed = messages.get(28..32).map_or(0, number);
                if changed & (libc::IFF_UP as u32) != 0 {
                    return true;
                }
            }
            _ => {}
        }
        let next = length.max(16).next_multiple_of(4);
        messages = messages.get(next..).unwrap_or_default();
    }
    false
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
    fn the_tunnel_is_the_one_that_leads_to_the_target() {
        let tunnels = Tunnels::default();
        let lan = interface("wlan0", "192.168.1.60");
        let work = interface("wg0", "10.8.0.2");
        let lab = interface("tun0", "10.10.14.7");
        let ip = |i: &Interface| Tunnel::Up(i.address.to_string());
        let all = [lan.clone(), work.clone(), lab.clone()];

        assert_eq!(tunnels.choose(&all[..1], None, None), Tunnel::None);
        assert_eq!(tunnels.choose(&all[..2], None, None), ip(&work));
        assert_eq!(tunnels.choose(&all, None, None), ip(&lab));
        let target = Some("10.10.11.42");
        assert_eq!(tunnels.choose(&all, Some(lab.address), target), ip(&lab));
        // It goes: the other one does not take its place.
        assert_eq!(
            tunnels.choose(&all[..2], Some(lan.address), target),
            Tunnel::Down("tun0".to_owned())
        );
        // Another target, which never had one.
        assert_eq!(
            tunnels.choose(&all[..1], Some(lan.address), Some("10.0.0.1")),
            Tunnel::None
        );
        assert_eq!(tunnels.choose(&all, Some(lab.address), target), ip(&lab));
    }

    #[test]
    fn the_address_of_a_target() {
        let ip = |text: &str| Some(text.parse::<IpAddr>().unwrap());
        assert_eq!(address("10.10.11.42"), ip("10.10.11.42"));
        assert_eq!(address("10.10.11.0/24"), ip("10.10.11.0"));
        assert_eq!(address("http://10.10.11.42:8080/x"), ip("10.10.11.42"));
        assert_eq!(address("nobody.knows.this.htb"), None);
        assert_eq!(route([127, 0, 0, 1].into()), ip("127.0.0.1"));
    }

    #[test]
    fn a_wireless_card_does_not_wake_anybody() {
        let message = |kind: u16, changed: u32| {
            let mut bytes = Vec::new();
            bytes.extend(32u32.to_ne_bytes());
            bytes.extend(kind.to_ne_bytes());
            bytes.extend([0; 22]);
            bytes.extend(changed.to_ne_bytes());
            bytes
        };
        assert!(!matters(&message(libc::RTM_NEWLINK, 0)));
        assert!(matters(&message(libc::RTM_NEWLINK, 1)));
        assert!(matters(&message(libc::RTM_NEWADDR, 0)));
        let mut both = message(libc::RTM_NEWLINK, 0);
        both.extend(message(libc::RTM_DELADDR, 0));
        assert!(matters(&both));
        assert!(!matters(&[]));
        assert!(!matters(&[1; 15]));
    }
}
