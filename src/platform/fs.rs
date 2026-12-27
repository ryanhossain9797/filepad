#[cfg(target_os = "linux")]
mod linux;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use self::linux as os;
#[cfg(windows)]
use self::windows as os;

use std::fs::{Metadata, Permissions};
use std::io;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Identity {
    Same,
    #[cfg_attr(
        all(windows, not(test)),
        expect(dead_code, reason = "Windows can't compare files yet")
    )]
    Different,
    #[cfg_attr(
        all(target_os = "linux", not(test)),
        expect(dead_code, reason = "Linux can always compare device and inode")
    )]
    Unknown,
}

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

pub fn identity(a: &Metadata, b: &Metadata) -> Identity {
    os::identity(a, b)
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
