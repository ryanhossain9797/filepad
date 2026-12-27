use std::ffi::OsString;
use std::fs::{self, Metadata, Permissions};
use std::io;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use rustix::fs::{Access, CWD, RenameFlags, access, renameat_with, statfs};

const LOCAL: [u32; 20] = [
    0xEF53,
    0x9123_683E,
    0x5846_5342,
    0xF2F5_2010,
    0x4D44,
    0x2011_BAB0,
    0x7366_746E,
    0x5346_544E,
    0x0102_1994,
    0x8584_58F6,
    0x794C_7630,
    0x9660,
    0x1501_3346,
    0x7371_7368,
    0xCA45_1A4E,
    0x2FC1_2FC1,
    0x482B,
    0x3153_464A,
    0x5265_4973,
    0xE0F5_E1E2,
];

#[expect(clippy::unnecessary_wraps, reason = "Windows has no permission modes")]
pub fn mode(meta: &Metadata) -> Option<u32> {
    Some(meta.permissions().mode())
}

#[expect(clippy::unnecessary_wraps, reason = "Windows has no permission modes")]
pub fn with_mode(mode: u32) -> Option<Permissions> {
    Some(Permissions::from_mode(mode))
}

pub fn is_executable(_path: &Path, meta: &Metadata) -> bool {
    meta.permissions().mode() & 0o111 != 0
}

pub fn is_hidden(_meta: &Metadata) -> bool {
    false
}

pub fn writable(path: &Path) -> bool {
    access(path, Access::WRITE_OK).is_ok()
}

pub fn is_local(dir: &Path) -> bool {
    statfs(dir).is_ok_and(|stat| LOCAL.contains(&(stat.f_type as u32)))
}

pub fn identity(a: &Metadata, b: &Metadata) -> super::Identity {
    if (a.dev(), a.ino()) == (b.dev(), b.ino()) {
        super::Identity::Same
    } else {
        super::Identity::Different
    }
}

pub fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        Err(rustix::io::Errno::INVAL) => {
            if fs::symlink_metadata(to).is_ok() {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            fs::rename(from, to)
        }
        result => Ok(result?),
    }
}

pub fn copy_symlink(from: &Path, to: &Path) -> io::Result<()> {
    symlink(fs::read_link(from)?, to)
}

pub fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    PathBuf::from(OsString::from_vec(bytes))
}
