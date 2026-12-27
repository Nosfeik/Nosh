//! Where the socket lives. The plugin works out the same path by the same
//! rules (`_nosh_find_socket` in `zsh/nosh.plugin.zsh`): change both.

use crate::sys;
use std::io;
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};

/// The folder of the socket: `$NOSH_RUNTIME_DIR` when set, else
/// `$XDG_RUNTIME_DIR/nosh` when that belongs to us (it does not after a
/// `sudo -E`), else `/tmp/nosh-<uid>`, as in containers.
pub fn dir() -> PathBuf {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty());
    if let Some(dir) = set("NOSH_RUNTIME_DIR") {
        return PathBuf::from(dir);
    }
    if let Some(dir) = set("XDG_RUNTIME_DIR").map(PathBuf::from)
        && std::fs::metadata(&dir).is_ok_and(|m| m.uid() == sys::uid())
    {
        return dir.join("nosh");
    }
    PathBuf::from(format!("/tmp/nosh-{}", sys::uid()))
}

pub fn socket(dir: &Path) -> PathBuf {
    dir.join("nosh.sock")
}

pub fn lock(dir: &Path) -> PathBuf {
    dir.join("nosh.lock")
}

/// Makes the folder, and refuses one that somebody else could have prepared
/// for us in `/tmp`.
pub fn prepare(dir: &Path) -> io::Result<()> {
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    let meta = std::fs::symlink_metadata(dir)?;
    if !meta.is_dir() || meta.uid() != sys::uid() || meta.mode() & 0o022 != 0 {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            "the runtime folder is not ours alone",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn a_folder_open_to_others_is_refused() {
        let base = std::env::temp_dir().join(format!("nosh-runtime-{}", std::process::id()));
        let good = base.join("good");
        prepare(&good).unwrap();
        assert_eq!(std::fs::metadata(&good).unwrap().mode() & 0o777, 0o700);

        let open = base.join("open");
        std::fs::create_dir(&open).unwrap();
        std::fs::set_permissions(&open, std::fs::Permissions::from_mode(0o777)).unwrap();
        assert!(prepare(&open).is_err());

        let link = base.join("link");
        std::os::unix::fs::symlink(&good, &link).unwrap();
        assert!(prepare(&link).is_err());
        std::fs::remove_dir_all(&base).unwrap();
    }
}
