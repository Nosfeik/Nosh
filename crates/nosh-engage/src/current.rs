//! What is in force: the engagement, the target and the variables, ready to
//! be exported, drawn or completed.

use crate::folder::{Engagement, Folder};
use crate::target::{Rules, Scope, Target};
use crate::tunnel;
use nosh_core::net::{Interface, Net};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// It never changes: when something does, there is another one, with a larger
/// `generation`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Current {
    pub generation: u64,
    /// Its name; empty when there is none, and there can be a target anyway.
    pub engagement: String,
    /// Where its files are.
    pub folder: PathBuf,
    /// Where the work is; empty when it was not said.
    pub dir: PathBuf,
    pub target: Option<Target>,
    /// All of them, as they were written, in that order.
    pub targets: Vec<String>,
    /// The lines of the scope, notes included.
    pub scope: Vec<String>,
    /// What the shells export: `TARGET`, `RPORT`, `URL`, `LHOST` and your own.
    pub vars: BTreeMap<String, String>,
    /// Whether the commands are being written down.
    pub log: bool,
    /// The VPN: the interface that leads to the target, else the first one.
    pub tunnel: Option<Interface>,
    /// The interface there was when the target was set, and is gone.
    pub lost: Option<String>,
    pub(crate) known: Rules,
}

impl Current {
    /// Read from the disk, for a command that runs by itself (`nosh pick`).
    /// In the daemon, use [`crate::current`]: it is in memory.
    pub fn read(settings: &nosh_config::section::Engage) -> Self {
        let Some(folder) = Folder::find(settings) else {
            return Self::default();
        };
        let name = folder.current();
        let engagement = folder.read(&name).unwrap_or_default();
        Self::new(&folder, &name, engagement, &Net::default().interfaces())
    }

    pub(crate) fn new(
        folder: &Folder,
        name: &str,
        from: Engagement,
        interfaces: &[Interface],
    ) -> Self {
        let target = from.target.as_deref().and_then(|t| Target::parse(t).ok());
        let address = target.as_ref().and_then(|t| t.place.address());
        let tunnel = tunnel::find(interfaces, address);
        let mut vars = BTreeMap::new();
        if let Some(target) = &target {
            if target.url {
                vars.insert("URL".to_owned(), target.text.clone());
            }
            if let Some(port) = target.port {
                vars.insert("RPORT".to_owned(), port.to_string());
            }
        }
        if let Some(tunnel) = &tunnel {
            vars.insert("LHOST".to_owned(), tunnel.address.to_string());
        }
        // What was set by hand wins.
        vars.extend(from.vars);
        if let Some(target) = &target {
            vars.insert("TARGET".to_owned(), target.host.clone());
        }
        let known: Vec<&String> = from.scope.iter().chain(&from.targets).collect();
        Self {
            generation: 0,
            engagement: name.to_owned(),
            folder: folder.of(name),
            dir: from.dir,
            known: Rules::new(&known),
            target,
            targets: from.targets,
            scope: from.scope,
            vars,
            log: from.log && !name.is_empty(),
            tunnel,
            lost: None,
        }
    }

    /// Whether a host is one of the targets, or in the scope. `Unknown` when
    /// there is no list, or nothing in it to compare with.
    pub fn covers(&self, host: &str) -> Scope {
        if self.known.is_empty() {
            return Scope::Unknown;
        }
        match Target::parse(host) {
            Ok(target) => self.known.check(&target.place),
            Err(_) => Scope::Unknown,
        }
    }

    /// The same, but for the generation.
    pub(crate) fn same(&self, other: &Self) -> bool {
        let mut other = other.clone();
        other.generation = self.generation;
        *self == other
    }

    /// As it goes to the shells: names and values in turn.
    pub fn pairs(&self) -> Vec<String> {
        let mut pairs = Vec::new();
        let mut add = |name: &str, value: String| pairs.extend([name.to_owned(), value]);
        add("generation", self.generation.to_string());
        add("engagement", self.engagement.clone());
        add("dir", self.dir.to_string_lossy().into_owned());
        add(
            "target",
            self.target
                .as_ref()
                .map(|t| t.text.clone())
                .unwrap_or_default(),
        );
        add(
            "shown",
            self.target.as_ref().map(Target::shown).unwrap_or_default(),
        );
        add("targets", self.targets.join("\n"));
        add("scope", self.scope.join("\n"));
        add("log", u8::from(self.log).to_string());
        add(
            "tunnel",
            self.tunnel
                .as_ref()
                .map(|t| t.address.to_string())
                .unwrap_or_default(),
        );
        add(
            "interface",
            self.tunnel
                .as_ref()
                .map(|t| t.name.clone())
                .unwrap_or_default(),
        );
        add("lost", self.lost.clone().unwrap_or_default());
        for (name, value) in &self.vars {
            if !value.contains('\0') {
                add(&format!("var.{name}"), value.clone());
            }
        }
        pairs
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn current(target: &str, vars: &[(&str, &str)], interfaces: &[(&str, &str)]) -> Current {
        let from = Engagement {
            target: Some(target.to_owned()),
            targets: vec![target.to_owned()],
            scope: vec!["10.10.11.0/24".to_owned()],
            vars: vars
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect(),
            ..Engagement::default()
        };
        let interfaces: Vec<Interface> = interfaces
            .iter()
            .map(|(name, address)| Interface {
                name: (*name).to_owned(),
                address: address.parse().unwrap(),
            })
            .collect();
        let folder = Folder::new(PathBuf::from("/x"));
        Current::new(&folder, "olmeca", from, &interfaces)
    }

    fn vars(current: &Current) -> String {
        let pairs: Vec<String> = current
            .vars
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        pairs.join(" ")
    }

    #[test]
    fn the_variables() {
        let tun = [("tun0", "10.10.14.7")];
        assert_eq!(
            vars(&current("10.10.11.42", &[("DOMAIN", "olmeca.htb")], &tun)),
            "DOMAIN=olmeca.htb LHOST=10.10.14.7 TARGET=10.10.11.42"
        );
        assert_eq!(
            vars(&current("https://portal.olmeca.htb:8443/x", &[], &[])),
            "RPORT=8443 TARGET=portal.olmeca.htb URL=https://portal.olmeca.htb:8443/x"
        );
        // Set by hand.
        assert_eq!(
            vars(&current(
                "10.10.11.42",
                &[("LHOST", "10.0.0.9"), ("TARGET", "x")],
                &tun
            )),
            "LHOST=10.0.0.9 TARGET=10.10.11.42"
        );
        assert_eq!(vars(&current("10.10.10.256", &[], &[])), "", "not a target");
    }

    #[test]
    fn what_is_known() {
        let current = current("portal.olmeca.htb", &[], &[]);
        assert_eq!(current.covers("10.10.11.9"), Scope::In);
        assert_eq!(current.covers("10.10.12.9"), Scope::Out);
        assert_eq!(current.covers("portal.olmeca.htb"), Scope::In);
        assert_eq!(current.covers("google.com"), Scope::Out);
        assert_eq!(Current::default().covers("10.10.12.9"), Scope::Unknown);
    }
}
