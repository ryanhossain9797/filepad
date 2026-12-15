use std::ffi::OsStr;
use std::fs::{self, Metadata, Permissions};
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::{MetadataExt, symlink_dir, symlink_file};
use std::path::{Path, PathBuf};

use windows_sys::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, MoveFileExW};

use super::Id;

const RUNNABLE: [&str; 4] = ["exe", "bat", "cmd", "com"];

pub fn mode(_meta: &Metadata) -> Option<u32> {
    None
}

pub fn with_mode(_mode: u32) -> Option<Permissions> {
    None
}

pub fn is_executable(path: &Path, _meta: &Metadata) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| RUNNABLE.iter().any(|r| ext.eq_ignore_ascii_case(r)))
}

pub fn is_hidden(meta: &Metadata) -> bool {
    meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0
}

pub fn is_local(_dir: &Path) -> bool {
    true
}

pub fn writable(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| !meta.permissions().readonly())
}

pub fn same_entry(_a: &Metadata, _b: &Metadata) -> bool {
    false
}

pub fn rename_no_replace(from: &Path, to: &Path) -> io::Result<()> {
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<u16>>()
    };
    let (from, to) = (wide(from), wide(to));
    // SAFETY: both arguments are NUL-terminated UTF-16 strings that outlive the call, and no flags means an existing target is never replaced. ~keep
    if unsafe { MoveFileExW(from.as_ptr(), to.as_ptr(), 0) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

pub fn copy_symlink(from: &Path, to: &Path) -> io::Result<()> {
    let target = fs::read_link(from)?;
    let resolved = from
        .parent()
        .map_or_else(|| target.clone(), |dir| dir.join(&target));
    if resolved.is_dir() {
        symlink_dir(target, to)
    } else {
        symlink_file(target, to)
    }
}

pub fn path_from_bytes(bytes: Vec<u8>) -> PathBuf {
    PathBuf::from(
        String::from_utf8(bytes)
            .unwrap_or_else(|err| String::from_utf8_lossy(err.as_bytes()).into_owned()),
    )
}

pub fn id(_meta: &Metadata) -> Option<Id> {
    None
}

pub struct Dir;

#[expect(
    clippy::unnecessary_wraps,
    reason = "Linux opens a handle that can fail"
)]
pub fn open_dir(_path: &Path) -> io::Result<Dir> {
    Ok(Dir)
}

pub fn entry_id(_dir: &Dir, _name: &OsStr) -> io::Result<Option<Id>> {
    Err(io::ErrorKind::Unsupported.into())
}

pub fn open_folder(_dir: &Dir, _name: &OsStr) -> io::Result<Option<(Dir, Id)>> {
    Err(io::ErrorKind::Unsupported.into())
}

pub fn remove(_dir: &Dir, _name: &OsStr, _folder: bool) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}
