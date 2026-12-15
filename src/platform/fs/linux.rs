use std::ffi::OsStr;
use std::ffi::OsString;
use std::fs::{self, Metadata, Permissions};
use std::io;
use std::os::fd::OwnedFd;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};

use rustix::fs::{
    Access, AtFlags, CWD, Mode, OFlags, RenameFlags, Stat, access, fstat, openat, renameat_with,
    statat, statfs, unlinkat,
};
use rustix::io::Errno;

use super::Id;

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

#[expect(
    clippy::unnecessary_wraps,
    reason = "Windows has no inode numbers here"
)]
pub fn id(meta: &Metadata) -> Option<Id> {
    Some(Id(
        (meta.dev(), meta.ino()),
        (
            meta.ctime(),
            meta.ctime_nsec(),
            meta.mtime(),
            meta.mtime_nsec(),
            meta.size(),
        ),
    ))
}

fn id_of(stat: &Stat) -> Id {
    Id(
        (stat.st_dev, stat.st_ino),
        (
            stat.st_ctime,
            stat.st_ctime_nsec as i64,
            stat.st_mtime,
            stat.st_mtime_nsec as i64,
            stat.st_size as u64,
        ),
    )
}

pub struct Dir(OwnedFd);

pub fn open_dir(path: &Path) -> io::Result<Dir> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
    Ok(Dir(openat(CWD, path, flags, Mode::empty())?))
}

pub fn entry_id(dir: &Dir, name: &OsStr) -> io::Result<Option<Id>> {
    match statat(&dir.0, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => Ok(Some(id_of(&stat))),
        Err(Errno::NOENT) => Ok(None),
        Err(err) => Err(err.into()),
    }
}

pub fn open_folder(dir: &Dir, name: &OsStr) -> io::Result<Option<(Dir, Id)>> {
    let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC;
    match openat(&dir.0, name, flags, Mode::empty()) {
        Ok(fd) => {
            let id = id_of(&fstat(&fd)?);
            Ok(Some((Dir(fd), id)))
        }
        Err(Errno::NOENT | Errno::LOOP | Errno::NOTDIR) => Ok(None),
        Err(err) => Err(err.into()),
    }
}

pub fn remove(dir: &Dir, name: &OsStr, folder: bool) -> io::Result<()> {
    let flags = if folder {
        AtFlags::REMOVEDIR
    } else {
        AtFlags::empty()
    };
    match unlinkat(&dir.0, name, flags) {
        Err(Errno::EXIST) => Err(io::ErrorKind::DirectoryNotEmpty.into()),
        result => Ok(result?),
    }
}
