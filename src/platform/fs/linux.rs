use std::ffi::OsString;
use std::fs::{self, Metadata, Permissions};
use std::io;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use rustix::fs::{Access, CWD, RenameFlags, access, renameat_with};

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

pub fn same_entry(a: &Metadata, b: &Metadata) -> bool {
    (a.dev(), a.ino()) == (b.dev(), b.ino())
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
