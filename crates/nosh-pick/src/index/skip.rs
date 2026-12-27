//! What the index leaves out: folders that never matter, and disks that could
//! make it wait.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

/// Left out wherever they are. A `*` stands for anything.
const NAMES: &[&str] = &[
    ".git",
    ".hg",
    ".svn",
    "node_modules",
    "__pycache__",
    ".cache",
    ".npm",
    ".Trash*",
    ".snapshots",
    "lost+found",
    "Cache",
    "Cache_Data",
    "CachedData",
    "Code Cache",
    "GPUCache",
    "DawnCache",
    "DawnGraphiteCache",
    "DawnWebGPUCache",
    "GrShaderCache",
    "ShaderCache",
    "shadercache",
];

const PLACES: &[&str] = &[
    "/proc",
    "/sys",
    "/dev",
    "/run",
    "/var/cache",
    "/var/lib/docker",
    "/var/lib/containerd",
    "/var/lib/containers",
    "/var/lib/systemd/coredump",
    "/timeshift",
    "~/.cargo/registry",
    "~/.cargo/git",
    "~/.gradle/caches",
    "~/.local/share/Trash",
    "~/.local/share/containers",
    "~/go/pkg/mod",
];

/// Disks of this machine. The others (network, FUSE, the kernel's own) are
/// not looked at: they can be slow, or never answer.
const DISKS: &[&str] = &[
    "ext2", "ext3", "ext4", "btrfs", "xfs", "f2fs", "bcachefs", "zfs", "jfs", "reiserfs", "vfat",
    "exfat", "ntfs", "ntfs3", "fuseblk", "overlay", "tmpfs", "ramfs", "squashfs", "erofs",
    "iso9660", "udf", "virtiofs", "hfsplus", "apfs",
];

/// What is left out unless it is asked for.
pub fn usual() -> impl Iterator<Item = &'static str> {
    NAMES.iter().chain(PLACES).copied()
}

#[derive(Debug, Default, Clone)]
pub struct Skip {
    names: HashSet<Vec<u8>>,
    /// Names with a `*`: what goes before it and after it.
    globs: Vec<(Vec<u8>, Vec<u8>)>,
    places: HashSet<PathBuf>,
}

impl Skip {
    /// The usual ones and `extra`: a name (`venv`, `*.bak`) or a path
    /// (`~/VMs`). With `!` before it, one of the usual that is wanted after all.
    pub fn new(home: &Path, extra: &[String]) -> Self {
        let mut skip = Self::default();
        let kept: HashSet<&str> = extra.iter().filter_map(|e| e.strip_prefix('!')).collect();
        for rule in usual().filter(|r| !kept.contains(r)) {
            skip.add(home, rule);
        }
        for rule in extra.iter().filter(|e| !e.starts_with('!')) {
            skip.add(home, rule);
        }
        skip
    }

    /// Only what can hang or has no end: for a look at one folder.
    pub fn mounts(mut self) -> Self {
        let table = std::fs::read("/proc/self/mountinfo").unwrap_or_default();
        self.places.extend(elsewhere(&table));
        self
    }

    fn add(&mut self, home: &Path, rule: &str) {
        let rule = rule.trim_end_matches('/');
        if rule.is_empty() {
            return;
        }
        if rule.contains('/') || rule == "~" {
            self.places.insert(expand(home, rule));
        } else if let Some((before, after)) = rule.split_once('*') {
            self.globs.push((before.into(), after.into()));
        } else {
            self.names.insert(rule.into());
        }
    }

    /// Whether what is inside of this folder is left out. `beside` says
    /// whether there is something with a name next to it.
    pub fn inside(&self, path: &Path, beside: impl Fn(&[u8]) -> bool) -> bool {
        let name = path.file_name().map_or(&b""[..], OsStr::as_bytes);
        self.names.contains(name)
            || self.places.contains(path)
            || self.globs.iter().any(|(before, after)| {
                name.len() >= before.len() + after.len()
                    && name.starts_with(before)
                    && name.ends_with(after)
            })
            // What cargo builds; a `target` of an engagement is another thing.
            || (name == b"target" && beside(b"Cargo.toml"))
    }
}

/// `~` and `~/x` in a home.
pub fn expand(home: &Path, text: &str) -> PathBuf {
    match text.strip_prefix('~') {
        Some("") => home.to_owned(),
        Some(rest) => match rest.strip_prefix('/') {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(text),
        },
        None => PathBuf::from(text),
    }
}

/// The places of `/proc/self/mountinfo` whose disk is not of this machine.
fn elsewhere(table: &[u8]) -> Vec<PathBuf> {
    table
        .split(|b| *b == b'\n')
        .filter_map(|line| {
            let mut fields = line.split(|b| *b == b' ');
            let place = fields.nth(4)?;
            let kind = fields.skip_while(|f| *f != b"-").nth(1)?;
            let kind = std::str::from_utf8(kind).ok()?;
            (!DISKS.contains(&kind) && place != b"/").then(|| unescape(place))
        })
        .collect()
}

/// A blank is `\040` there.
fn unescape(text: &[u8]) -> PathBuf {
    let mut out = Vec::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        let code = text.get(at + 1..at + 4).filter(|_| text[at] == b'\\');
        let code = code.and_then(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 8).ok());
        out.push(code.unwrap_or(text[at]));
        at += if code.is_some() { 4 } else { 1 };
    }
    PathBuf::from(std::ffi::OsString::from_vec(out))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_never_matters_is_left_out() {
        let extra = ["venv", "*.bak", "~/VMs/", "!node_modules"].map(str::to_owned);
        let skip = Skip::new(Path::new("/home/x"), &extra);
        for (path, want) in [
            ("/proc", true),
            ("/home/x/proc", false),
            ("/home/x/p/.git", true),
            ("/home/x/.gitlab", false),
            ("/home/x/.cache", true),
            ("/home/x/.cargo/registry", true),
            ("/srv/.cargo/registry", false),
            ("/home/x/p/venv", true),
            ("/home/x/old.bak", true),
            ("/home/x/VMs", true),
            ("/srv/VMs", false),
            ("/home/x/p/node_modules", false),
            ("/media/.Trash-1000", true),
            ("/home/x/target", false),
        ] {
            assert_eq!(skip.inside(Path::new(path), |_| false), want, "{path}");
        }
        assert!(skip.inside(Path::new("/home/x/p/target"), |n| n == b"Cargo.toml"));
    }

    #[test]
    fn only_the_disks_of_this_machine() {
        let table = b"\
22 1 0:20 / / rw,relatime shared:1 - ext4 /dev/sda1 rw
23 22 0:21 / /proc rw shared:5 - proc proc rw
24 22 0:22 / /mnt/el\\040nas rw - nfs4 nas:/x rw
25 22 0:23 / /home rw shared:2 master:1 - btrfs /dev/sdb rw
26 22 0:24 / /home/x/box rw - fuse.sshfs box: rw
broken
";
        let want = ["/proc", "/mnt/el nas", "/home/x/box"].map(PathBuf::from);
        assert_eq!(elsewhere(table), want);
    }

    #[test]
    fn a_tilde_is_the_home() {
        let home = Path::new("/home/x");
        for (text, want) in [
            ("~", "/home/x"),
            ("~/a", "/home/x/a"),
            ("/a", "/a"),
            ("~b/a", "~b/a"),
        ] {
            assert_eq!(expand(home, text), Path::new(want));
        }
    }
}
