//! How full the disk of this folder is, as `df` counts it.

use super::load::{critical, from};
use super::ram::{SAYS, Taken, say};
use super::{Around, Cost, Does, Group, Icon, Kind, Said, State, Tones};
use nosh_config::Token;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

pub const KIND: Kind = Kind {
    title: ["Disco", "Disk"],
    group: Group::System,
    cost: Cost::File,
    does: Does::Find(find),
    icon: Icon::new("\u{f0a0}").called(["disco", "disk"]).needed(),
    tones: Tones::new(Token::Dim),
    turn: 6,
    row: Some(6),
    options: &[SAYS, from("90"), critical("95")],
    sample: "92%",
    sampled: State::Attention,
    ..Kind::NEW
};

fn find(around: &Around) -> Option<Said> {
    // One over the network may take long.
    if around.here.shared.disk.slow(around.cwd()) {
        return None;
    }
    say(around, taken(around.cwd())?)
}

/// What is only for root counts neither as free nor as part of it.
fn taken(folder: &Path) -> Option<Taken> {
    let folder = std::ffi::CString::new(folder.as_os_str().as_bytes()).ok()?;
    // SAFETY: zeros are a valid one, and both pointers live through the call.
    let disk = unsafe {
        let mut disk: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(folder.as_ptr(), &raw mut disk) != 0 {
            return None;
        }
        disk
    };
    let kib = |blocks: u64| blocks.saturating_mul(disk.f_frsize) / 1024;
    let used = disk.f_blocks.saturating_sub(disk.f_bfree);
    Some(Taken {
        total: kib(used + disk.f_bavail),
        free: kib(disk.f_bavail),
    })
}

#[cfg(test)]
mod tests {
    use super::super::around::tests::says;
    use super::super::load::tests::around;
    use super::*;
    use nosh_config::section::Piece;

    #[test]
    fn only_when_it_is_nearly_full() {
        let with = |free| Taken { total: 100, free };
        let nearly = say(&around(Piece::Disk, &[]), with(8));
        assert_eq!(nearly, Some(Said::new(KIND.sample).state(KIND.sampled)));
        assert_eq!(say(&around(Piece::Disk, &[]), with(52)), None);
    }

    #[test]
    fn the_one_of_the_folder() {
        let disk = taken(Path::new("/")).unwrap();
        assert!(disk.total >= disk.free);
        assert_eq!(taken(Path::new("/nowhere/at/all")), None);
        // One without blocks has nothing to fill.
        assert_eq!(
            says(Piece::Disk, Path::new("/proc"), &[], &["show=always"]),
            None
        );
    }
}
