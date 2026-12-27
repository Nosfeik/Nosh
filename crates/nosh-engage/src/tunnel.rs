//! The VPN: which interface it is, and being told when it changes. The kernel
//! is asked; nothing goes out.

use nosh_core::net::Interface;
use std::io;
use std::net::{IpAddr, UdpSocket};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

/// The tunnel to work through: the one the kernel would use to reach the
/// target, else the first one, `tun0` before `wg0`.
pub fn find(interfaces: &[Interface], target: Option<IpAddr>) -> Option<Interface> {
    let mut tunnels: Vec<(usize, &Interface)> = interfaces
        .iter()
        .filter_map(|i| Some((rank(i)?, i)))
        .collect();
    tunnels.sort_by(|a, b| (a.0, &a.1.name).cmp(&(b.0, &b.1.name)));
    let through = target.filter(|_| tunnels.len() > 1).and_then(route);
    tunnels
        .iter()
        .find(|(_, i)| Some(i.address) == through)
        .or(tunnels.first())
        .map(|(_, i)| (*i).clone())
}

fn rank(interface: &Interface) -> Option<usize> {
    let IpAddr::V4(address) = interface.address else {
        return None;
    };
    // `tun` and a number: `tunl0` is something of the kernel's.
    let kind = interface
        .name
        .trim_end_matches(|c: char| c.is_ascii_digit());
    (!address.is_link_local())
        .then(|| ["tun", "tap", "wg", "ppp"].iter().position(|k| *k == kind))
        .flatten()
}

/// The address of ours that would talk to `target`. Connecting a UDP socket
/// only looks up the routing table: no packet is sent.
fn route(target: IpAddr) -> Option<IpAddr> {
    let any = if target.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let socket = UdpSocket::bind(any).ok()?;
    socket.connect((target, 9)).ok()?;
    socket.local_addr().ok().map(|a| a.ip())
}

/// Hears of the addresses and routes that come and go, sleeping until then.
pub struct Watcher(OwnedFd);

impl Watcher {
    pub fn new() -> io::Result<Self> {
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
        // SAFETY: `fd` is a descriptor just made, and nobody else has it.
        let fd = unsafe { OwnedFd::from_raw_fd(fd) };
        // SAFETY: all zeros is a valid address of this family; the pointer and
        // the size are those of `address`.
        let bound = unsafe {
            let mut address: libc::sockaddr_nl = std::mem::zeroed();
            address.nl_family = libc::AF_NETLINK as libc::sa_family_t;
            address.nl_groups =
                (libc::RTMGRP_LINK | libc::RTMGRP_IPV4_IFADDR | libc::RTMGRP_IPV4_ROUTE) as u32;
            libc::bind(
                fd.as_raw_fd(),
                (&raw const address).cast(),
                size_of::<libc::sockaddr_nl>() as libc::socklen_t,
            )
        };
        if bound != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self(fd))
    }

    /// Until something changes. What it was is not read: the caller looks.
    pub fn wait(&self) -> io::Result<()> {
        let mut buffer = [0u8; 8192];
        loop {
            // SAFETY: the buffer is as long as said.
            let read = unsafe {
                libc::recv(
                    self.0.as_raw_fd(),
                    buffer.as_mut_ptr().cast(),
                    buffer.len(),
                    0,
                )
            };
            if read > 0 {
                return Ok(());
            }
            let error = io::Error::last_os_error();
            match error.raw_os_error() {
                // More happened than fits: something changed, surely.
                Some(libc::ENOBUFS) => return Ok(()),
                Some(libc::EINTR) => {}
                _ => return Err(error),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn interfaces(list: &[(&str, &str)]) -> Vec<Interface> {
        list.iter()
            .map(|(name, address)| Interface {
                name: (*name).to_owned(),
                address: address.parse().unwrap(),
            })
            .collect()
    }

    #[test]
    fn the_first_tunnel() {
        let list = interfaces(&[
            ("lo", "127.0.0.1"),
            ("wlan0", "192.168.1.20"),
            ("wg0", "10.8.0.2"),
            ("tun1", "10.9.0.2"),
            ("tun0", "fe80::1"),
            ("tun0", "10.10.14.7"),
            ("tunl0", "10.0.0.1"),
        ]);
        assert_eq!(find(&list, None).unwrap().address.to_string(), "10.10.14.7");
        assert_eq!(find(&list[..3], None).unwrap().name, "wg0");
        assert_eq!(find(&list[..2], None), None);
        // No route to it goes through any of these made-up ones.
        let target = Some("192.0.2.1".parse().unwrap());
        assert_eq!(find(&list, target).unwrap().name, "tun0");
    }

    #[test]
    fn the_kernel_is_heard() {
        assert!(Watcher::new().is_ok());
    }
}
