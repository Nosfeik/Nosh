//! Notices when a file changes, without asking for it every so often.

use std::collections::HashSet;
use std::ffi::CString;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

pub struct Watch {
    fd: Option<OwnedFd>,
    files: Vec<PathBuf>,
    folders: HashSet<PathBuf>,
}

impl Watch {
    pub fn new(files: Vec<PathBuf>) -> Self {
        // SAFETY: no memory is involved.
        let fd = unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) };
        let mut watch = Self {
            // SAFETY: it was just opened, and nobody else has it.
            fd: (fd >= 0).then(|| unsafe { OwnedFd::from_raw_fd(fd) }),
            files,
            folders: HashSet::new(),
        };
        watch.look();
        watch
    }

    pub fn fd(&self) -> Option<RawFd> {
        self.fd.as_ref().map(AsRawFd::as_raw_fd)
    }

    /// Watches the folders that are there: editors and nosh itself put a new
    /// file in the place of the old one. A folder that is not there yet is
    /// tried again after each change made here.
    pub fn look(&mut self) {
        let Some(fd) = self.fd() else { return };
        for file in &self.files {
            // Where it is written, and where it really is if it is a link.
            let real = std::fs::canonicalize(file).ok();
            for path in [Some(file.clone()), real].into_iter().flatten() {
                let Some(folder) = path.parent().map(Path::to_owned) else {
                    continue;
                };
                if self.folders.contains(&folder) {
                    continue;
                }
                let Ok(name) = CString::new(folder.as_os_str().as_bytes()) else {
                    continue;
                };
                let events =
                    libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_DELETE | libc::IN_ONLYDIR;
                // SAFETY: the name is a string that lives through the call.
                let added = unsafe { libc::inotify_add_watch(fd, name.as_ptr(), events) };
                if added >= 0 {
                    self.folders.insert(folder);
                }
            }
        }
    }

    /// Takes what there is to read. `true` when it may be about these files.
    pub fn changed(&mut self) -> bool {
        let Some(fd) = self.fd() else { return false };
        let mut buffer = [0u8; 4096];
        let mut about = false;
        loop {
            // SAFETY: the buffer is as long as said.
            let read = unsafe { libc::read(fd, buffer.as_mut_ptr().cast(), buffer.len()) };
            if read <= 0 {
                return about;
            }
            let text = &buffer[..read as usize];
            about |= self.files.iter().any(|file| {
                let real = std::fs::canonicalize(file).ok();
                let names = [Some(file.clone()), real];
                names
                    .iter()
                    .flatten()
                    .filter_map(|p| p.file_name())
                    .any(|name| {
                        let name = name.as_bytes();
                        text.windows(name.len()).any(|w| w == name)
                    })
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_noticed_through_a_link_too() {
        let dir = std::env::temp_dir().join(format!("nosh-watch-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("dotfiles")).unwrap();
        std::fs::create_dir_all(dir.join("config")).unwrap();
        let (real, link) = (
            dir.join("dotfiles/mine.toml"),
            dir.join("config/config.toml"),
        );
        std::fs::write(&real, "").unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let mut watch = Watch::new(vec![link.clone(), dir.join("not/there.toml")]);
        assert!(!watch.changed());
        std::fs::write(&real, "slow = 1\n").unwrap();
        assert!(watch.changed());
        assert!(!watch.changed());
        std::fs::write(dir.join("config/other"), "").unwrap();
        assert!(!watch.changed());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
