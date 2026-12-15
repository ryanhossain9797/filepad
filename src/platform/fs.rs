#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use self::linux as os;
#[cfg(windows)]
use self::windows as os;

use std::ffi::{OsStr, OsString};
use std::fs::{Metadata, Permissions};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, PartialEq, Eq)]
pub enum BadName {
    Char(char),
    Reserved,
}

pub fn mode(meta: &Metadata) -> Option<u32> {
    os::mode(meta)
}

pub fn with_mode(mode: u32) -> Option<Permissions> {
    os::with_mode(mode)
}

pub fn is_executable(path: &Path, meta: &Metadata) -> bool {
    meta.is_file() && os::is_executable(path, meta)
}

pub fn is_hidden(name: &str, meta: Option<&Metadata>) -> bool {
    name.starts_with('.') || meta.is_some_and(os::is_hidden)
}

pub fn writable(path: &Path) -> bool {
    os::writable(path)
}

pub fn is_local(dir: &Path) -> bool {
    os::is_local(dir)
}

pub fn same_entry(a: &Metadata, b: &Metadata) -> bool {
    os::same_entry(a, b)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id((u64, u64), (i64, i64, i64, i64, u64));

impl Id {
    fn same_file(self, other: Self) -> bool {
        self.0 == other.0
    }
}

pub fn id(meta: &Metadata) -> Option<Id> {
    os::id(meta)
}

pub struct Copied {
    pub name: OsString,
    pub source: Option<Id>,
    pub copy: Option<Id>,
    pub kind: Kind,
}

pub enum Kind {
    Leaf,
    Special,
    Folder(Vec<Copied>),
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Left {
    pub count: usize,
    pub more: bool,
}

impl Left {
    pub fn any(self) -> bool {
        self.count > 0 || self.more
    }

    pub fn add(&mut self, other: Self) {
        self.count += other.count;
        self.more |= other.more;
    }
}

const ONE: Left = Left {
    count: 1,
    more: false,
};

fn parent_of(path: &Path) -> Option<&Path> {
    match path.parent() {
        Some(parent) if parent.as_os_str().is_empty() => Some(Path::new(".")),
        parent => parent,
    }
}

pub fn remove_copied(from: &Path, to: &Path, copied: &Copied) -> io::Result<Left> {
    let (Some(from_parent), Some(to_parent), Some(to_name)) =
        (parent_of(from), parent_of(to), to.file_name())
    else {
        return Ok(ONE);
    };
    let (source, copy) = (os::open_dir(from_parent)?, os::open_dir(to_parent)?);
    Ok(retire(&source, &copy, to_name, copied)?.left)
}

struct Retired {
    removed: bool,
    left: Left,
}

fn retire(
    source: &os::Dir,
    copy: &os::Dir,
    copy_name: &OsStr,
    entry: &Copied,
) -> io::Result<Retired> {
    let kept = |left| {
        Ok(Retired {
            removed: false,
            left,
        })
    };
    let gone = |left| {
        Ok(Retired {
            removed: true,
            left,
        })
    };
    let children = match &entry.kind {
        Kind::Special => return kept(Left::default()),
        Kind::Leaf => None,
        Kind::Folder(children) => Some(children),
    };
    let (Some(source_id), Some(copy_id)) = (entry.source, entry.copy) else {
        return kept(ONE);
    };
    let matches = |found: Id, wanted: Id| {
        if children.is_some() {
            found.same_file(wanted)
        } else {
            found == wanted
        }
    };
    match os::entry_id(source, &entry.name)? {
        None => return gone(Left::default()),
        Some(found) if !matches(found, source_id) => return kept(ONE),
        Some(_) => {}
    }
    if !os::entry_id(copy, copy_name)?.is_some_and(|found| matches(found, copy_id)) {
        return kept(ONE);
    }
    let Some(children) = children else {
        return match os::remove(source, &entry.name, false) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
            _ => gone(Left::default()),
        };
    };
    let opened = (
        os::open_folder(source, &entry.name)?,
        os::open_folder(copy, copy_name)?,
    );
    let (Some((source_folder, found_source)), Some((copy_folder, found_copy))) = opened else {
        return kept(ONE);
    };
    if !(found_source.same_file(source_id) && found_copy.same_file(copy_id)) {
        return kept(ONE);
    }
    let (mut all, mut left) = (true, Left::default());
    for child in children {
        let retired = retire(&source_folder, &copy_folder, &child.name, child)?;
        all &= retired.removed;
        left.add(retired.left);
    }
    match os::remove(source, &entry.name, true) {
        Err(err) if err.kind() == io::ErrorKind::DirectoryNotEmpty => {
            left.more |= all;
            kept(left)
        }
        Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
        _ => gone(left),
    }
}

pub fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    os::rename_no_replace(from, to)
}

pub fn copy_symlink(from: &Path, to: &Path) -> io::Result<()> {
    os::copy_symlink(from, to)
}

pub fn bad_name(name: &str) -> Option<BadName> {
    if cfg!(windows) {
        windows_name(name)
    } else {
        posix_name(name)
    }
}

fn posix_name(name: &str) -> Option<BadName> {
    name.chars()
        .find(|&c| c == '/' || c == '\0')
        .map(BadName::Char)
}

fn windows_name(name: &str) -> Option<BadName> {
    if let Some(c) = name
        .chars()
        .find(|&c| u32::from(c) < 0x20 || "<>:\"/\\|?*".contains(c))
    {
        return Some(BadName::Char(c));
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_lowercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix)
            .is_some_and(|n| matches!(n.as_bytes(), [b'1'..=b'9']))
    };
    let device =
        ["con", "prn", "aux", "nul"].contains(&stem.as_str()) || numbered("com") || numbered("lpt");
    (device || name.ends_with(['.', ' '])).then_some(BadName::Reserved)
}

pub fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    os::path_from_bytes(bytes)
}

#[cfg(test)]
mod tests;
