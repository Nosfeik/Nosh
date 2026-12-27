//! What can be the value of a flag or an argument, by its kind.

use crate::answer::{Answer, Group, Item, Set, Suffix, What};
use crate::hashes;
use crate::request::{Request, Typed, cook};
use crate::world::{Host, World};
use nosh_spec::{Kind, Lang, Value, fold, suggestions, table, wordlists};
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The variables that can hold each kind, the first one that is set wins: the
/// one of the specs, and those of Exegol and Metasploit.
pub fn variables(kind: Kind) -> &'static [&'static str] {
    match kind.name() {
        "target" | "host" | "ip" | "hostport" => &["TARGET", "RHOST", "RHOSTS"],
        "domain" => &["DOMAIN"],
        "url" => &["URL"],
        "lhost" => &["LHOST", "ATTACKER_IP"],
        "lport" => &["LPORT"],
        "port" | "ports" => &["RPORT"],
        "interface" => &["IFACE", "INTERFACE"],
        "resolver" => &["DNS", "DC_IP"],
        "dc" => &["DC", "DC_IP", "DC_HOST"],
        // Not `USERNAME`: in zsh that is who owns the shell.
        "user" => &["USER"],
        "password" => &["PASSWORD"],
        "nthash" => &["NTHASH", "NT_HASH"],
        "device" => &["ANDROID_SERIAL"],
        "package" => &["PKG"],
        _ => &[],
    }
}

/// Ports to listen on, the usual ones first.
const LISTEN: &[&str] = &["4444", "443", "80", "53", "9001", "8000"];

pub struct Values<'a> {
    pub request: &'a Request,
    pub world: &'a dyn World,
    pub typed: &'a Typed,
}

impl Values<'_> {
    /// Adds what fits a value whose text starts at byte `from` of the word.
    pub fn of(&self, answer: &mut Answer, value: &Value, title: &str, mut from: usize) {
        let whole = &self.typed.text;
        let mut done = BTreeSet::new();
        if !value.list.is_empty()
            && let Some(at) = whole[from..].rfind(value.list)
        {
            done.extend(whole[from..from + at].split(value.list));
            from += at + value.list.len();
        }
        let part = &whole[from..];
        let title = if title.is_empty() {
            value.kind.text().get(self.request.lang)
        } else {
            title
        };
        if value.at_file && part.starts_with('@') {
            answer.skip = self.typed.skip(from + 1);
            answer
                .groups
                .push(self.group(What::Files(""), "files", title));
            return;
        }
        answer.skip = self.typed.skip(from);

        let suffix = match value.list.chars().next() {
            Some(sign) if value.list.len() == 1 => Suffix::Sign(sign),
            _ => Suffix::Space,
        };
        let start = answer.groups.len();
        if !value.choices.is_empty() {
            let items = value
                .choices
                .iter()
                .map(|choice| Item::new(choice.value, choice.text.get(self.request.lang)));
            let items = items.filter(|i| !done.contains(i.value.as_str())).collect();
            self.closed(answer, "values", title, items, part, suffix);
        } else if !value.table.is_empty() {
            let items = table(value.table)
                .iter()
                .filter(|e| !e.deprecated && !done.contains(e.value))
                .map(|entry| {
                    let text = entry.text.get(self.request.lang);
                    let note = if entry.group || text.is_empty() {
                        entry.category
                    } else {
                        text
                    };
                    (Item::new(entry.value, note), entry.words)
                })
                .collect();
            if value.table == "hashcat-modos" && part.is_empty() {
                let items = self.for_the_hash(items);
                self.closed_set(answer, title, items, false, suffix);
            } else {
                self.table(answer, title, items, part, suffix);
            }
        } else {
            let kinds = std::iter::once(value.kind).chain(value.or.iter().copied());
            for kind in kinds {
                self.kind(answer, kind, value, title, part, suffix, &done);
            }
            merge(&mut answer.groups);
        }
        if answer.groups.len() == start && !value.default.is_empty() && value.default != part {
            let note = self.say("por defecto", "default");
            let items = vec![Item::new(value.default, note)];
            self.closed(answer, "values", title, items, part, Suffix::Space);
        }
        if answer.groups.len() == start {
            answer
                .groups
                .push(self.group(What::Message, "messages", title));
        }
    }

    #[expect(clippy::too_many_arguments)]
    fn kind(
        &self,
        answer: &mut Answer,
        kind: Kind,
        value: &Value,
        title: &str,
        part: &str,
        suffix: Suffix,
        done: &BTreeSet<&str>,
    ) {
        let mut add = |what, tag| answer.groups.push(self.group(what, tag, title));
        let variable = self.variable(kind, part);
        let mut plain: Vec<Item> = Vec::new();
        let tag = match kind.name() {
            "target" | "host" | "hostport" | "dc" | "identity" | "ip" | "cidr" | "domain" => {
                let mut hosts = self.targets();
                hosts.extend(self.world.hosts());
                hosts.retain(|h| match kind.name() {
                    "ip" => h.name.parse::<std::net::IpAddr>().is_ok(),
                    "cidr" => h.name.contains('/'),
                    "domain" => {
                        h.name.contains('.') && h.name.contains(|c: char| c.is_alphabetic())
                    }
                    "target" => true,
                    _ => !h.name.contains('/'),
                });
                plain.extend(hosts.into_iter().map(|h| Item::new(h.name, h.note)));
                "hosts"
            }
            "resolver" => {
                let list = self.world.resolvers();
                plain.extend(list.into_iter().map(|h| Item::new(h.name, h.note)));
                "hosts"
            }
            "url" => {
                self.urls(answer, title, part, variable);
                return;
            }
            "lhost" => {
                plain.extend(self.addresses().into_iter().map(|(n, a)| Item::new(a, n)));
                "hosts"
            }
            "interface" => {
                plain.extend(self.addresses().into_iter().map(|(n, a)| Item::new(n, a)));
                "interfaces"
            }
            "lport" => {
                plain.extend(LISTEN.iter().map(|p| Item::new(*p, "")));
                "ports"
            }
            "bool" => {
                plain.extend(["true", "false"].map(|v| Item::new(v, "")));
                "values"
            }
            "command" => {
                add(What::Commands, "commands");
                return;
            }
            "wordlist" | "userlist" | "passlist" | "rules" => {
                let purpose = match (kind.name(), value.purpose) {
                    ("userlist", _) => "users",
                    ("passlist", _) => "passwords",
                    ("rules", "") => "rules",
                    (_, purpose) => purpose,
                };
                if let Some(set) = self.wordlists(purpose, part) {
                    add(What::Matches(vec![set]), "wordlists");
                }
                add(What::Files(""), "files");
                return;
            }
            _ if matches!(kind.path(), "dir" | "write_dir") => {
                add(What::Dirs, "directories");
                return;
            }
            _ if !kind.path().is_empty() => {
                add(What::Files(pattern(kind.name())), "files");
                return;
            }
            _ => {
                let known = suggestions(kind.name()).iter();
                plain.extend(known.map(|c| Item::new(c.value, c.text.get(self.request.lang))));
                "values"
            }
        };
        let mut seen = BTreeSet::new();
        // What the variable already offers, by its name or by its value.
        let same = |value: &str| {
            let item = variable.as_ref().map(|v| &v.0);
            item.is_some_and(|i| i.value == value || i.note == value)
        };
        plain.retain(|i| {
            !done.contains(i.value.as_str()) && !same(&i.value) && seen.insert(i.value.clone())
        });
        let (mut plain, loose) = pick(plain, part);
        // `Cookie: ` and `cifs/` are the start of something.
        let open: Vec<Item> = plain
            .extract_if(.., |i| i.value.ends_with([' ', '/']))
            .collect();
        let mut sets = Vec::new();
        if let Some((item, raw)) = variable {
            sets.push(Set {
                items: vec![item],
                raw,
                suffix,
                ..Set::default()
            });
        }
        for (items, suffix) in [(plain, suffix), (open, Suffix::Nothing)] {
            sets.push(Set {
                items,
                loose,
                suffix,
                ..Set::default()
            });
        }
        sets.retain(|s| !s.items.is_empty());
        if !sets.is_empty() {
            add(What::Matches(sets), tag);
        }
    }

    /// The session's variable for a kind: by its name while nothing is
    /// typed, and its value for who starts to type it. The second is whether
    /// it goes in the line as it is.
    fn variable(&self, kind: Kind, part: &str) -> Option<(Item, bool)> {
        let (name, value) = self.request.var(variables(kind))?;
        let literal = self.request.quote == Some('\'');
        if part.is_empty() && !literal {
            let note = value.unwrap_or("••••••");
            return Some((Item::new(format!("${name}"), note), true));
        }
        let value = value.filter(|v| v.starts_with(part) && !v.is_empty())?;
        Some((Item::new(value, format!("${name}")), false))
    }

    /// The targets of the engagement of this shell, one per line; the one of
    /// now has its variable.
    fn targets(&self) -> Vec<Host> {
        let list = match self.request.vars.get("NOSH_TARGETS") {
            Some(Some(list)) => list.as_str(),
            _ => "",
        };
        let names = list.lines().map(str::trim).filter(|n| !n.is_empty());
        names.map(|name| Host::new(name, "")).collect()
    }

    /// Interfaces and their addresses, the tunnels first: from there the
    /// target sees us.
    fn addresses(&self) -> Vec<(String, String)> {
        let mut list: Vec<(u8, String, String)> = self
            .world
            .interfaces()
            .into_iter()
            .filter(|(_, address)| address.is_ipv4())
            .map(|(name, address)| {
                let tunnel = ["tun", "tap", "wg", "ppp"]
                    .iter()
                    .any(|t| name.starts_with(t));
                let order = match (tunnel, address.is_loopback()) {
                    (true, _) => 0,
                    (_, false) => 1,
                    _ => 2,
                };
                (order, name, address.to_string())
            })
            .collect();
        list.sort();
        list.into_iter().map(|(_, n, a)| (n, a)).collect()
    }

    fn urls(&self, answer: &mut Answer, title: &str, part: &str, variable: Option<(Item, bool)>) {
        let mut sets = Vec::new();
        if let Some((item, raw)) = variable {
            sets.push(Set {
                items: vec![item],
                raw,
                ..Set::default()
            });
        }
        let schemes = ["http://", "https://"];
        let literal = self.request.quote == Some('\'');
        if let Some((name, Some(target))) = self.request.var(&["TARGET", "RHOST"])
            && !target.contains(['/', ' '])
        {
            let host = if part.is_empty() && !literal {
                format!("${name}")
            } else {
                target.to_owned()
            };
            let items = schemes.map(|s| Item::new(format!("{s}{host}/"), target));
            sets.push(Set {
                items: items.into(),
                raw: true,
                suffix: Suffix::Nothing,
                ..Set::default()
            });
        }
        let mut hosts = self.targets();
        hosts.extend(self.world.hosts());
        let mut seen = BTreeSet::new();
        let items = hosts
            .iter()
            .filter(|h| !h.name.contains([':', '/']) && seen.insert(&h.name))
            .flat_map(|h| schemes.map(|s| Item::new(format!("{s}{}/", h.name), &h.note)))
            .collect();
        let (items, loose) = pick(items, part);
        sets.push(Set {
            items,
            loose,
            suffix: Suffix::Nothing,
            ..Set::default()
        });
        sets.retain(|s| !s.items.is_empty());
        if !sets.is_empty() {
            answer
                .groups
                .push(self.group(What::Matches(sets), "urls", title));
        }
    }

    /// The lists for a purpose that are in this machine, the best first; a few
    /// of each when it is not known what for.
    fn wordlists(&self, purpose: &str, part: &str) -> Option<Set> {
        // Whoever writes a path knows where it goes.
        if part.contains('/') || part.starts_with('~') {
            return None;
        }
        let items: Vec<Item> = if let Some(purpose) = wordlists::purpose(purpose) {
            self.lists(purpose, usize::MAX)
        } else {
            wordlists::purposes()
                .iter()
                .flat_map(|p| self.lists(p, 2))
                .collect()
        };
        let mut seen = BTreeSet::new();
        let part = fold(part);
        let items: Vec<Item> = items
            .into_iter()
            .filter(|i| fold(&i.shown).contains(&part) && seen.insert(i.value.clone()))
            .collect();
        (!items.is_empty()).then_some(Set {
            items,
            loose: true,
            ..Set::default()
        })
    }

    fn lists(&self, purpose: &wordlists::Purpose, most: usize) -> Vec<Item> {
        found(self.world, purpose)
            .take(most)
            .map(|(path, size, root)| Item {
                shown: path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
                value: path.to_string_lossy().into_owned(),
                note: format!("{} · {}", root.text.get(self.request.lang), bytes(size)),
            })
            .collect()
    }

    /// A closed list.
    fn closed(
        &self,
        answer: &mut Answer,
        tag: &'static str,
        title: &str,
        items: Vec<Item>,
        part: &str,
        suffix: Suffix,
    ) {
        let (items, loose) = pick(items, part);
        if !items.is_empty() {
            let set = Set {
                items,
                loose,
                suffix,
                ..Set::default()
            };
            answer
                .groups
                .push(self.group(What::Matches(vec![set]), tag, title));
        }
    }

    /// A long list, found by what is typed or by what it means.
    fn table(
        &self,
        answer: &mut Answer,
        title: &str,
        items: Vec<(Item, &str)>,
        part: &str,
        suffix: Suffix,
    ) {
        let start = fold(part);
        let begin: Vec<Item> = items
            .iter()
            .filter(|(i, _)| fold(&i.value).starts_with(&start))
            .map(|(i, _)| i.clone())
            .collect();
        let (items, loose) = if begin.is_empty() && part.len() > 1 {
            let like = |(i, words): &&(Item, &str)| {
                [&i.value, &i.note, *words]
                    .iter()
                    .any(|text| fold(text).contains(&start))
            };
            (
                items.iter().filter(like).map(|(i, _)| i.clone()).collect(),
                true,
            )
        } else {
            let loose = other_case(&begin, part);
            (begin, loose)
        };
        self.closed_set(answer, title, items, loose, suffix);
    }

    /// The modes that fit the hash of the line, or the first one of its file.
    /// All of them when there is no hash, or it says nothing.
    fn for_the_hash(&self, items: Vec<(Item, &str)>) -> Vec<Item> {
        let words = self
            .request
            .before
            .iter()
            .skip(1)
            .chain(&self.request.after);
        let modes = words
            .map(|word| cook(word))
            .filter(|word| !word.starts_with('-'))
            .find_map(|word| {
                let mut modes = hashes::modes(&word);
                if modes.is_empty() && !word.contains('$') {
                    let path = match word.strip_prefix("~/") {
                        Some(rest) => self.world.home().join(rest),
                        None => PathBuf::from(&word),
                    };
                    modes = hashes::modes(&self.world.first_line(&path)?);
                }
                (!modes.is_empty()).then_some(modes)
            })
            .unwrap_or_default();
        if modes.is_empty() {
            return items.into_iter().map(|(item, _)| item).collect();
        }
        let named = |mode: &&str| items.iter().find(|(i, _)| i.value == *mode);
        modes
            .iter()
            .filter_map(named)
            .map(|(i, _)| i.clone())
            .collect()
    }

    fn closed_set(
        &self,
        answer: &mut Answer,
        title: &str,
        items: Vec<Item>,
        loose: bool,
        suffix: Suffix,
    ) {
        if items.is_empty() {
            return;
        }
        let set = Set {
            items,
            loose,
            suffix,
            ..Set::default()
        };
        answer
            .groups
            .push(self.group(What::Matches(vec![set]), "values", title));
    }

    fn group(&self, what: What, tag: &'static str, title: &str) -> Group {
        Group {
            what,
            tag,
            title: title.to_owned(),
        }
    }

    fn say(&self, es: &'static str, en: &'static str) -> &'static str {
        match self.request.lang {
            Lang::Es => es,
            Lang::En => en,
        }
    }
}

/// The lists of a purpose that are in this machine: where, how big, and of
/// which collection.
pub fn found<'a>(
    world: &'a dyn World,
    purpose: &'a wordlists::Purpose,
) -> impl Iterator<Item = (PathBuf, u64, &'static wordlists::Root)> + 'a {
    let home = world.home();
    let mut roots: Vec<(&str, Option<PathBuf>)> = Vec::new();
    // Those that come compressed are of no use to a tool as they are.
    let lists = purpose.lists.iter().filter(|list| !list.packed);
    lists.filter_map(move |list| {
        let root = wordlists::roots().iter().find(|r| r.id == list.root)?;
        let place = match roots.iter().find(|(id, _)| *id == root.id) {
            Some((_, place)) => place.clone(),
            None => {
                let mut dirs = root.dirs.iter().map(|dir| match dir.strip_prefix("~/") {
                    Some(rest) => home.join(rest),
                    None => PathBuf::from(dir),
                });
                let place = dirs.find(|dir| world.is_dir(dir));
                roots.push((root.id, place.clone()));
                place
            }
        }?;
        [list.path, list.was]
            .iter()
            .filter(|name| !name.is_empty())
            .map(|name| place.join(name))
            .find_map(|path| Some((world.size(&path)?, path)))
            .map(|(size, path)| (path, size, root))
    })
}

/// Whether some begin like it only if capitals do not count: zsh, unless told
/// so, would not take `raw-md` for `Raw-MD5`.
fn other_case(items: &[Item], part: &str) -> bool {
    items.iter().any(|i| !i.value.starts_with(part))
}

/// Those that begin like what was typed. When none does, those that have it
/// somewhere, in their name or their description: the second says so.
fn pick(items: Vec<Item>, part: &str) -> (Vec<Item>, bool) {
    if part.is_empty() {
        return (items, false);
    }
    let start = fold(part);
    if items.iter().any(|i| fold(&i.value).starts_with(&start)) {
        let begin = items.into_iter();
        let begin = begin.filter(|i| fold(&i.value).starts_with(&start));
        let begin: Vec<Item> = begin.collect();
        let loose = other_case(&begin, part);
        return (begin, loose);
    }
    if part.len() < 2 {
        return (Vec::new(), false);
    }
    let items = items.into_iter();
    let like = items.filter(|i| fold(&i.value).contains(&start) || fold(&i.note).contains(&start));
    (like.collect(), true)
}

/// Files are asked for once, whatever the kinds that want them: with their
/// pattern if they agree in it.
fn merge(groups: &mut Vec<Group>) {
    let mut files: Option<usize> = None;
    let mut at = 0;
    while let Some(group) = groups.get(at) {
        if let What::Files(pattern) = group.what {
            match files {
                Some(first) => {
                    if groups[first].what != What::Files(pattern) {
                        groups[first].what = What::Files("");
                    }
                    groups.remove(at);
                    continue;
                }
                None => files = Some(at),
            }
        }
        at += 1;
    }
    // Last, so that they are not between two lists of nosh.
    if let Some(first) = files {
        let group = groups.remove(first);
        groups.push(group);
    }
}

/// The files of a kind that has its own extensions.
fn pattern(kind: &str) -> &'static str {
    match kind {
        "apk" => "*.(apk|apks|apkm|xapk|aab)(-.)",
        "pcap" => "*.(pcap|pcapng|cap)(-.)",
        "cert" => "*.(pfx|p12|pem|crt|cer|der)(-.)",
        "ticket" => "*.(ccache|kirbi)(-.)",
        _ => "",
    }
}

/// `133 MB`
fn bytes(size: u64) -> String {
    let mut size = size as f64;
    for unit in ["B", "KB", "MB"] {
        if size < 1000.0 {
            return if size < 10.0 && unit != "B" {
                format!("{size:.1} {unit}")
            } else {
                format!("{size:.0} {unit}")
            };
        }
        size /= 1000.0;
    }
    format!("{size:.1} GB")
}
