//! What only this machine knows: its addresses, the hosts it has names for,
//! the wordlists that are there.

use nosh_core::Session;
use nosh_core::disk::Kind;
use std::collections::HashMap;
use std::io::Read;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::time::SystemTime;

pub trait World {
    fn home(&self) -> PathBuf;
    /// Those that are up, with an address.
    fn interfaces(&self) -> Vec<(String, IpAddr)>;
    /// The size of a file; `None` when it is not there.
    fn size(&self, path: &Path) -> Option<u64>;
    fn is_dir(&self, path: &Path) -> bool;
    /// How a text file starts: its first line, if it is not too long.
    fn first_line(&self, path: &Path) -> Option<String>;
    /// The hosts of `/etc/hosts` and of ssh.
    fn hosts(&self) -> Vec<Host>;
    fn resolvers(&self) -> Vec<Host>;
}

/// A name or an address, and what else is known of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Host {
    pub name: String,
    pub note: String,
}

impl Host {
    pub fn new(name: impl Into<String>, note: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            note: note.into(),
        }
    }
}

/// The real one, for the shell of a session.
pub struct Machine<'a>(pub &'a Session);

impl World for Machine<'_> {
    fn home(&self) -> PathBuf {
        self.0.shell().home.clone()
    }

    fn interfaces(&self) -> Vec<(String, IpAddr)> {
        let list = self.0.shared.net.interfaces();
        list.into_iter().map(|i| (i.name, i.address)).collect()
    }

    fn size(&self, path: &Path) -> Option<u64> {
        // The first question never waits for a disk that does not answer.
        (self.0.shared.disk.kind(path) == Kind::File)
            .then(|| std::fs::metadata(path).ok())?
            .map(|m| m.len())
    }

    fn is_dir(&self, path: &Path) -> bool {
        self.0.shared.disk.kind(path) == Kind::Dir
    }

    fn first_line(&self, path: &Path) -> Option<String> {
        let path = self.0.shell().cwd.join(path);
        // Not a pipe, which would wait for ever.
        self.size(&path)?;
        let file = std::fs::File::open(&path).ok()?;
        if !file.metadata().ok()?.is_file() {
            return None;
        }
        let mut start = Vec::new();
        file.take(4096).read_to_end(&mut start).ok()?;
        let line = start.split(|b| *b == b'\n').next()?;
        String::from_utf8(line.to_vec()).ok()
    }

    fn hosts(&self) -> Vec<Host> {
        let ssh = self.home().join(".ssh");
        let mut hosts = self.read(Path::new("/etc/hosts"), etc_hosts).to_vec();
        hosts.extend_from_slice(&self.read(&ssh.join("config"), ssh_config));
        hosts.extend_from_slice(&self.read(&ssh.join("known_hosts"), known_hosts));
        hosts
    }

    fn resolvers(&self) -> Vec<Host> {
        self.read(Path::new("/etc/resolv.conf"), resolv_conf)
            .to_vec()
    }
}

type Known = HashMap<PathBuf, (SystemTime, Arc<[Host]>)>;

impl Machine<'_> {
    /// Reads a file again only when it changes.
    fn read(&self, path: &Path, parse: fn(&str) -> Vec<Host>) -> Arc<[Host]> {
        /// Nobody has a `known_hosts` of this size; and if so, it can wait.
        const MOST: u64 = 4 * 1024 * 1024;
        static KNOWN: OnceLock<Mutex<Known>> = OnceLock::new();
        let nothing = || Arc::from([]);
        if self.0.shared.disk.kind(path) != Kind::File {
            return nothing();
        }
        let Ok(meta) = std::fs::metadata(path) else {
            return nothing();
        };
        let changed = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let mut known = KNOWN
            .get_or_init(Mutex::default)
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some((when, hosts)) = known.get(path)
            && *when == changed
        {
            return hosts.clone();
        }
        if !meta.is_file() || meta.len() > MOST {
            return nothing();
        }
        let bytes = std::fs::read(path).unwrap_or_default();
        let hosts: Arc<[Host]> = parse(&String::from_utf8_lossy(&bytes)).into();
        if known.len() > 64 {
            known.clear();
        }
        known.insert(path.to_owned(), (changed, hosts.clone()));
        hosts
    }
}

fn etc_hosts(text: &str) -> Vec<Host> {
    let mut hosts = Vec::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or_default();
        let mut words = line.split_whitespace();
        let Some(address) = words.next().filter(|a| a.parse::<IpAddr>().is_ok()) else {
            continue;
        };
        let names: Vec<&str> = words.collect();
        // The names every machine has say nothing.
        let mine =
            address.starts_with("127.") || address.contains("::") || address == "255.255.255.255";
        if mine && names.iter().all(|n| boring(n)) {
            continue;
        }
        hosts.push(Host::new(address, names.join(" ")));
        hosts.extend(names.iter().map(|name| Host::new(*name, address)));
    }
    hosts
}

fn boring(name: &str) -> bool {
    name.starts_with("localhost") || name.starts_with("ip6-") || name == "broadcasthost"
}

fn known_hosts(text: &str) -> Vec<Host> {
    let mut hosts = Vec::new();
    for line in text.lines().filter(|l| !l.starts_with(['#', '@', '|'])) {
        let Some(names) = line.split_whitespace().next() else {
            continue;
        };
        for name in names.split(',') {
            // `[10.10.10.5]:2222`
            let name = name
                .strip_prefix('[')
                .and_then(|n| n.split(']').next())
                .unwrap_or(name);
            if !name.contains(['*', '?', '!', '|']) {
                hosts.push(Host::new(name, "ssh"));
            }
        }
    }
    hosts
}

fn ssh_config(text: &str) -> Vec<Host> {
    let mut hosts: Vec<Host> = Vec::new();
    let mut block = 0;
    for line in text.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once([' ', '\t', '=']) else {
            continue;
        };
        let value = value.trim_start_matches([' ', '\t', '=']);
        if key.eq_ignore_ascii_case("host") {
            block = hosts.len();
            hosts.extend(
                value
                    .split_whitespace()
                    .filter(|n| !n.contains(['*', '?', '!']))
                    .map(|n| Host::new(n, "ssh")),
            );
        } else if key.eq_ignore_ascii_case("hostname") {
            for host in hosts.iter_mut().skip(block) {
                value.clone_into(&mut host.note);
            }
        } else if key.eq_ignore_ascii_case("match") {
            block = hosts.len();
        }
    }
    hosts
}

fn resolv_conf(text: &str) -> Vec<Host> {
    text.lines()
        .filter_map(|l| l.strip_prefix("nameserver"))
        .map(|address| Host::new(address.trim(), "/etc/resolv.conf"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(hosts: &[Host]) -> Vec<(&str, &str)> {
        hosts
            .iter()
            .map(|h| (h.name.as_str(), h.note.as_str()))
            .collect()
    }

    #[test]
    fn hosts_of_the_system() {
        let hosts = etc_hosts(
            "127.0.0.1 localhost\n::1 localhost ip6-localhost\n\
             10.10.10.5\tdc01.corp.local dc01 # lab\nnonsense here\n",
        );
        assert_eq!(
            names(&hosts),
            [
                ("10.10.10.5", "dc01.corp.local dc01"),
                ("dc01.corp.local", "10.10.10.5"),
                ("dc01", "10.10.10.5"),
            ]
        );
    }

    #[test]
    fn hosts_of_ssh() {
        let known = known_hosts(
            "|1|abc=|def= ssh-ed25519 AAAA\n[10.10.10.7]:2222,web ssh-rsa AAAA\n*.corp ssh-rsa A\n",
        );
        assert_eq!(names(&known), [("10.10.10.7", "ssh"), ("web", "ssh")]);
        let config =
            ssh_config("Host *\n  User x\nHost vps jump\n  HostName 203.0.113.9\nHost pi\n");
        assert_eq!(
            names(&config),
            [
                ("vps", "203.0.113.9"),
                ("jump", "203.0.113.9"),
                ("pi", "ssh")
            ]
        );
    }
}
