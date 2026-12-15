#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use self::linux as os;
#[cfg(windows)]
use self::windows as os;

use std::ffi::OsString;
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
#[cfg_attr(
    windows,
    expect(dead_code, reason = "Windows has no inode numbers here")
)]
pub struct Id(u64, u64);

pub fn id(meta: &Metadata) -> Option<Id> {
    os::id(meta)
}

pub struct Copied {
    pub name: OsString,
    pub id: Option<Id>,
    pub kind: Kind,
}

pub enum Kind {
    Leaf,
    Special,
    Folder(Vec<Copied>),
}

pub fn remove_copied(from: &Path, copied: &Copied) -> io::Result<usize> {
    let parent = match from.parent() {
        Some(parent) if parent.as_os_str().is_empty() => Path::new("."),
        Some(parent) => parent,
        None => return Ok(1),
    };
    Ok(retire(&os::open_dir(parent)?, copied)?.left)
}

struct Retired {
    removed: bool,
    left: usize,
}

fn retire(dir: &os::Dir, entry: &Copied) -> io::Result<Retired> {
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
    if matches!(entry.kind, Kind::Special) {
        return kept(0);
    }
    let Some(id) = entry.id else {
        return kept(1);
    };
    match os::entry_id(dir, &entry.name)? {
        None => return gone(0),
        Some(found) if found != id => return kept(1),
        Some(_) => {}
    }
    let Kind::Folder(children) = &entry.kind else {
        return match os::remove(dir, &entry.name, false) {
            Err(err) if err.kind() != io::ErrorKind::NotFound => Err(err),
            _ => gone(0),
        };
    };
    let folder = match os::open_folder(dir, &entry.name)? {
        Some((folder, found)) if found == id => folder,
        _ => return kept(1),
    };
    let (mut all, mut left) = (true, 0);
    for child in children {
        let retired = retire(&folder, child)?;
        all &= retired.removed;
        left += retired.left;
    }
    match os::remove(dir, &entry.name, true) {
        Err(err) if err.kind() == io::ErrorKind::DirectoryNotEmpty => kept(left + usize::from(all)),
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
