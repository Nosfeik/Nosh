//! The file of the index, and the way it looks in memory, which are the same:
//! it is mapped, so nobody keeps a copy of it.
//!
//! ```text
//! header   what follows and how much of it
//! folders  one record each, a folder always before what is inside it
//! dates    when each folder last changed, to know whether to read it again
//! roots    the paths where it started, each ended by NUL
//! names    what is in each folder, one after another
//! ```
//!
//! A name ends in NUL, or in `/` when it is a folder: neither can be part of
//! one, so a search can run over all the names at once.

use std::fs::File;
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};

const MAGIC: [u8; 8] = *b"noshidx3";
pub const NO_PARENT: u32 = u32::MAX;

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
struct Header {
    magic: [u8; 8],
    /// Which roots and exclusions it was made with.
    settings: u64,
    folders: u64,
    roots: u64,
    names: u64,
    entries: u64,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Folder {
    pub parent: u32,
    /// Where its name starts: in `roots` if it has no parent, else in `names`.
    pub name: u32,
    /// Where its entries start. They end where the next folder's start.
    pub start: u32,
    /// How many it has.
    pub count: u32,
}

const HEADER: usize = size_of::<Header>();
const FOLDER: usize = size_of::<Folder>();

/// An index ready to be written.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Tree {
    pub settings: u64,
    pub folders: Vec<Folder>,
    pub dates: Vec<i64>,
    pub roots: Vec<u8>,
    pub names: Vec<u8>,
}

impl Tree {
    fn header(&self) -> Header {
        Header {
            magic: MAGIC,
            settings: self.settings,
            folders: self.folders.len() as u64,
            roots: self.roots.len() as u64,
            names: self.names.len() as u64,
            entries: self.folders.iter().map(|f| u64::from(f.count)).sum(),
        }
    }

    /// Writes it beside its place and then puts it there in one step: whoever
    /// is reading the old one goes on with it.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let dir = path.parent().unwrap_or(Path::new("."));
        crate::disk::private_dir(dir)?;
        let new = path.with_extension(format!("{}.new", std::process::id()));
        let result = self.write(&new).and_then(|()| std::fs::rename(&new, path));
        if result.is_err() {
            let _ = std::fs::remove_file(&new);
        }
        result
    }

    fn write(&self, path: &Path) -> io::Result<()> {
        let mut file = crate::disk::private_file(path)?;
        let header = [self.header()];
        file.write_all(bytes(&header))?;
        file.write_all(bytes(&self.folders))?;
        file.write_all(bytes(&self.dates))?;
        file.write_all(&self.roots)?;
        file.write_all(&self.names)
    }
}

/// Types made only of integers, without padding: any bytes are one of them,
/// and all of its bytes can be read.
trait Plain: Copy {}
impl Plain for Header {}
impl Plain for Folder {}
impl Plain for i64 {}

fn bytes<T: Plain>(list: &[T]) -> &[u8] {
    // SAFETY: `Plain` types have no padding, and a slice is contiguous.
    unsafe { std::slice::from_raw_parts(list.as_ptr().cast(), size_of_val(list)) }
}

/// A file mapped to be read. Only for files of ours that nobody writes in
/// place (see [`Tree::save`]).
struct Map {
    start: *const u8,
    size: usize,
}

// SAFETY: it is only read, and unmapped when nobody has it any more.
unsafe impl Send for Map {}
// SAFETY: as above.
unsafe impl Sync for Map {}

impl Map {
    fn new(file: &File, size: usize) -> io::Result<Self> {
        // SAFETY: a new private mapping of an open file; the result is checked.
        let start = unsafe {
            libc::mmap(
                std::ptr::null_mut(),
                size,
                libc::PROT_READ,
                libc::MAP_PRIVATE,
                file.as_raw_fd(),
                0,
            )
        };
        if start == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: our own mapping; it is only advice.
        unsafe { libc::madvise(start, size, libc::MADV_WILLNEED) };
        Ok(Self {
            start: start.cast(),
            size,
        })
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: the mapping is that long and lives as long as `self`.
        unsafe { std::slice::from_raw_parts(self.start, self.size) }
    }
}

impl Drop for Map {
    fn drop(&mut self) {
        // SAFETY: mapped by us with this size, and nobody has it any more.
        unsafe {
            libc::munmap(self.start.cast_mut().cast(), self.size);
        }
    }
}

enum Data {
    Mapped { map: Map, header: Header },
    Made(Box<Tree>),
}

/// An index, from its file or just made.
pub struct Index {
    data: Data,
}

impl Index {
    pub fn open(path: &Path) -> io::Result<Self> {
        let file = File::open(path)?;
        let size = usize::try_from(file.metadata()?.len()).unwrap_or(0);
        let wrong = || io::Error::new(io::ErrorKind::InvalidData, "not an index");
        if size < HEADER {
            return Err(wrong());
        }
        let map = Map::new(&file, size)?;
        // SAFETY: long enough, and a mapping starts at a page.
        let header = unsafe { map.start.cast::<Header>().read() };
        let whole = (HEADER as u64)
            .checked_add(header.folders.saturating_mul(FOLDER as u64 + 8))
            .and_then(|n| n.checked_add(header.roots))
            .and_then(|n| n.checked_add(header.names));
        if header.magic != MAGIC || whole != Some(size as u64) {
            return Err(wrong());
        }
        let index = Self {
            data: Data::Mapped { map, header },
        };
        if !index.sound() {
            return Err(wrong());
        }
        Ok(index)
    }

    pub fn of(tree: Tree) -> Self {
        Self {
            data: Data::Made(Box::new(tree)),
        }
    }

    /// Whether every place it speaks of is inside of it, so that the rest can
    /// trust it.
    fn sound(&self) -> bool {
        let (folders, names, roots) = (self.folders(), self.names().len(), self.roots().len());
        let mut start = 0;
        let ends = |text: &[u8], end: &[u8]| {
            text.is_empty() || text.last().is_some_and(|b| end.contains(b))
        };
        folders.iter().enumerate().all(|(at, f)| {
            let grows = f.start >= start && f.start as usize <= names;
            start = f.start;
            grows
                && if f.parent == NO_PARENT {
                    (f.name as usize) < roots
                } else {
                    (f.parent as usize) < at && (f.name as usize) < names
                }
        }) && ends(self.names(), b"\0/")
            && ends(self.roots(), b"\0")
    }

    fn part(&self, from: usize, size: usize) -> &[u8] {
        match &self.data {
            Data::Mapped { map, .. } => &map.bytes()[from..from + size],
            Data::Made(_) => &[],
        }
    }

    pub fn folders(&self) -> &[Folder] {
        match &self.data {
            Data::Made(tree) => &tree.folders,
            Data::Mapped { header, .. } => {
                let count = header.folders as usize;
                let part = self.part(HEADER, count * FOLDER);
                // SAFETY: that many records, at a multiple of their alignment
                // (the header is 48 bytes), and any bytes are a record.
                unsafe { std::slice::from_raw_parts(part.as_ptr().cast(), count) }
            }
        }
    }

    pub fn dates(&self) -> &[i64] {
        match &self.data {
            Data::Made(tree) => &tree.dates,
            Data::Mapped { header, .. } => {
                let count = header.folders as usize;
                let part = self.part(HEADER + count * FOLDER, count * 8);
                // SAFETY: as in `folders`; header and records are multiples
                // of eight.
                unsafe { std::slice::from_raw_parts(part.as_ptr().cast(), count) }
            }
        }
    }

    fn roots(&self) -> &[u8] {
        match &self.data {
            Data::Made(tree) => &tree.roots,
            Data::Mapped { header, .. } => {
                let from = HEADER + header.folders as usize * (FOLDER + 8);
                self.part(from, header.roots as usize)
            }
        }
    }

    pub fn names(&self) -> &[u8] {
        match &self.data {
            Data::Made(tree) => &tree.names,
            Data::Mapped { header, .. } => {
                let from = HEADER + header.folders as usize * (FOLDER + 8) + header.roots as usize;
                self.part(from, header.names as usize)
            }
        }
    }

    pub fn settings(&self) -> u64 {
        match &self.data {
            Data::Made(tree) => tree.settings,
            Data::Mapped { header, .. } => header.settings,
        }
    }

    /// Files and folders it knows.
    pub fn entries(&self) -> usize {
        match &self.data {
            Data::Made(tree) => tree.folders.iter().map(|f| f.count as usize).sum(),
            Data::Mapped { header, .. } => header.entries as usize,
        }
    }

    /// Where the entries of a folder are in `names`.
    pub fn block(&self, folder: usize) -> std::ops::Range<usize> {
        let folders = self.folders();
        let start = folders[folder].start as usize;
        let end = folders
            .get(folder + 1)
            .map_or(self.names().len(), |f| f.start as usize);
        start..end
    }

    /// The name of a folder; the whole path if it is a root.
    pub fn name(&self, folder: usize) -> &[u8] {
        let record = self.folders()[folder];
        let text = if record.parent == NO_PARENT {
            &self.roots()[record.name as usize..]
        } else {
            &self.names()[record.name as usize..]
        };
        until_end(text, record.parent == NO_PARENT)
    }

    /// The path of a folder, without `/` at the end (the root is empty).
    pub fn folder_path(&self, folder: usize) -> Vec<u8> {
        let mut parts = Vec::new();
        let mut at = folder;
        loop {
            parts.push(self.name(at));
            match self.folders()[at].parent {
                NO_PARENT => break,
                parent => at = parent as usize,
            }
        }
        let mut path = Vec::with_capacity(parts.iter().map(|p| p.len() + 1).sum());
        for (place, part) in parts.iter().rev().enumerate() {
            if place == 0 {
                path.extend_from_slice(part);
                while path.last() == Some(&b'/') {
                    path.pop();
                }
            } else {
                path.push(b'/');
                path.extend_from_slice(part);
            }
        }
        path
    }

    /// The path at a place of `names`, and whether it is a folder.
    pub fn path_at(&self, place: usize) -> (Vec<u8>, bool) {
        let mut path = self.folder_path(self.folder_at(place));
        let name = until_end(&self.names()[place..], false);
        path.push(b'/');
        path.extend_from_slice(name);
        (path, self.names().get(place + name.len()) == Some(&b'/'))
    }

    /// The folder whose entries are at a place of `names`.
    pub fn folder_at(&self, place: usize) -> usize {
        self.folders()
            .partition_point(|f| f.start as usize <= place)
            .saturating_sub(1)
    }

    /// The folder with a path, when it was read.
    pub fn find(&self, path: &Path) -> Option<usize> {
        use std::os::unix::ffi::OsStrExt;
        let path = path.as_os_str().as_bytes();
        let folders = self.folders();
        let (mut at, mut rest) = folders.iter().enumerate().find_map(|(at, f)| {
            if f.parent != NO_PARENT {
                return None;
            }
            let root = self.name(at);
            let rest = path.strip_prefix(root)?;
            (rest.is_empty() || rest[0] == b'/' || root.ends_with(b"/")).then_some((at, rest))
        })?;
        while let Some(start) = rest.iter().position(|b| *b != b'/') {
            let part = rest[start..].split(|b| *b == b'/').next()?;
            // What is inside of a folder comes right after it.
            let end = self.end(at);
            at = (at + 1..end)
                .find(|f| folders[*f].parent as usize == at && self.name(*f) == part)?;
            rest = &rest[start + part.len()..];
        }
        Some(at)
    }

    /// The first folder after `folder` that is not inside of it.
    pub fn end(&self, folder: usize) -> usize {
        let folders = self.folders();
        // The parents of what is inside are never before `folder`.
        folders[folder + 1..]
            .iter()
            .position(|f| f.parent == NO_PARENT || (f.parent as usize) < folder)
            .map_or(folders.len(), |n| folder + 1 + n)
    }
}

/// A name, up to its end.
pub fn until_end(text: &[u8], root: bool) -> &[u8] {
    let end = if root {
        memchr::memchr(0, text)
    } else {
        memchr::memchr2(0, b'/', text)
    };
    &text[..end.unwrap_or(text.len())]
}

/// Where the index is kept: `~/.cache/nosh/files-<machine>.idx`. A container
/// that shares the home has other files, and so another index.
pub fn place(cache: &Path) -> PathBuf {
    let machine = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    let machine: String = machine
        .trim()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .take(64)
        .collect();
    cache.join(format!("files-{machine}.idx"))
}
