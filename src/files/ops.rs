use std::ffi::OsStr;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::files::file_type;
use crate::platform::fs::{self as native, BadName, Identity};

const COPY_BUFFER: usize = 1 << 20;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Conflict {
    Overwrite,
    Fail,
    Rename,
}

impl Conflict {
    pub fn overwrites(self) -> bool {
        self == Conflict::Overwrite
    }
}

#[derive(Debug, thiserror::Error)]
#[error("cancelled")]
pub struct Cancelled;

pub fn is_cancelled(err: &io::Error) -> bool {
    err.get_ref()
        .and_then(|inner| inner.downcast_ref::<Cancelled>())
        .is_some()
}

#[derive(Debug, thiserror::Error)]
pub enum NameError {
    #[error("The name can't be empty")]
    Empty,
    #[error("The name can't contain {}", .0.escape_default())]
    Forbidden(char),
    #[error("\"{0}\" isn't allowed as a name")]
    Reserved(String),
    #[error("Something called {0} is already here")]
    Taken(String),
    #[error("Couldn't find a free name for {0}")]
    NoFreeName(String),
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Debug, thiserror::Error)]
pub enum Clash {
    #[error("can't replace a file with a folder")]
    FileWithFolder,
    #[error("can't replace a folder with a file")]
    FolderWithFile,
}

impl From<Clash> for io::Error {
    fn from(clash: Clash) -> Self {
        io::Error::other(clash)
    }
}

#[derive(Debug, thiserror::Error)]
#[error("can't copy a folder into itself")]
pub struct IntoItself;

impl From<IntoItself> for io::Error {
    fn from(into_itself: IntoItself) -> Self {
        io::Error::other(into_itself)
    }
}

#[derive(Debug, thiserror::Error)]
#[error("can't tell whether it's the folder it would merge into, so it stayed")]
pub struct Unproven;

impl From<Unproven> for io::Error {
    fn from(unproven: Unproven) -> Self {
        io::Error::other(unproven)
    }
}

pub fn same_folder(a: &Path, b: &Path) -> bool {
    a == b
        || matches!((fs::metadata(a), fs::metadata(b)), (Ok(a), Ok(b)) if a.is_dir() && native::identity(&a, &b) == Identity::Same)
}

fn merges_into_itself(identity: Identity) -> io::Result<bool> {
    match identity {
        Identity::Same => Ok(true),
        Identity::Different => Ok(false),
        Identity::Unknown => Err(Unproven.into()),
    }
}

pub fn is_inside(path: &Path, folder: &Path) -> bool {
    if !fs::symlink_metadata(folder).is_ok_and(|meta| meta.is_dir()) {
        return false;
    }
    let (Ok(folder), Some(parent)) = (fs::canonicalize(folder), path.parent()) else {
        return false;
    };
    fs::canonicalize(parent).is_ok_and(|parent| parent.starts_with(folder))
}

pub fn free_name(path: &Path) -> PathBuf {
    if fs::symlink_metadata(path).is_err() {
        return path.to_owned();
    }
    let name = path.file_name().unwrap_or_default().as_encoded_bytes();
    let (stem, ext) = split_extension(name);
    (2..=u32::MAX)
        .map(|n| {
            let mut candidate = stem.to_vec();
            candidate.extend(format!(" ({n})").bytes());
            candidate.extend(ext);
            // SAFETY: `candidate` is the name's own encoded bytes split before a '.' and joined with ASCII, which `from_encoded_bytes_unchecked` allows. ~keep
            path.with_file_name(unsafe { OsStr::from_encoded_bytes_unchecked(&candidate) })
        })
        .find(|candidate| fs::symlink_metadata(candidate).is_err())
        .unwrap_or_else(|| path.to_owned())
}

pub fn replace_via_part(
    target: &Path,
    write: impl FnOnce(&Path) -> io::Result<()>,
) -> io::Result<()> {
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(".filepad-part");
    let part = target.with_file_name(name);
    let _ = fs::remove_file(&part);
    write(&part)
        .and_then(|()| fs::rename(&part, target))
        .inspect_err(|_| {
            let _ = fs::remove_file(&part);
        })
}

pub fn sync_folder_of(path: &Path) {
    if let Some(folder) = path.parent().filter(|f| !f.as_os_str().is_empty()) {
        let _ = sync_folder(folder);
    }
}

pub fn sync_folder(folder: &Path) -> io::Result<()> {
    match File::open(folder) {
        Ok(folder) => folder.sync_all(),
        Err(_) => Ok(()),
    }
}

fn split_extension(name: &[u8]) -> (&[u8], &[u8]) {
    let Some(dot) = name.iter().rposition(|&b| b == b'.').filter(|&i| i > 0) else {
        return (name, &[]);
    };
    let (stem, ext) = name.split_at(dot);
    match stem.strip_suffix(b".tar") {
        Some(inner) if !inner.is_empty() => name.split_at(inner.len()),
        _ => (stem, ext),
    }
}

pub fn trash(paths: &[PathBuf]) -> Result<(), trash::Error> {
    trash::delete_all(paths)
}

pub fn delete_permanently(path: &Path) -> io::Result<()> {
    if fs::symlink_metadata(path)?.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
}

pub fn rename(from: &Path, new_name: &str) -> Result<PathBuf, NameError> {
    check_name(new_name)?;
    let to = from.with_file_name(new_name);
    if to == from {
        return Ok(to);
    }
    if let Ok(existing) = fs::symlink_metadata(&to) {
        let source = fs::symlink_metadata(from)?;
        if native::identity(&existing, &source) != Identity::Same {
            return Err(NameError::Taken(new_name.to_owned()));
        }
    }
    fs::rename(from, &to)?;
    Ok(to)
}

fn check_name(name: &str) -> Result<(), NameError> {
    if name.trim().is_empty() {
        return Err(NameError::Empty);
    }
    match native::bad_name(name) {
        Some(BadName::Char(c)) => return Err(NameError::Forbidden(c)),
        Some(BadName::Reserved) => return Err(NameError::Reserved(name.to_owned())),
        None => {}
    }
    if name == "." || name == ".." {
        return Err(NameError::Reserved(name.to_owned()));
    }
    Ok(())
}

pub fn available(dir: &Path, name: &str) -> Result<PathBuf, NameError> {
    check_name(name)?;
    let path = dir.join(name);
    if fs::symlink_metadata(&path).is_ok() {
        return Err(NameError::Taken(name.to_owned()));
    }
    Ok(path)
}

pub fn create(dir: &Path, name: &str, folder: bool) -> Result<PathBuf, NameError> {
    check_name(name)?;
    for _ in 0..100 {
        let path = free_name(&dir.join(name));
        let created = if folder {
            fs::create_dir(&path)
        } else {
            OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map(drop)
        };
        match created {
            Ok(()) => return Ok(path),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(err) => return Err(err.into()),
        }
    }
    Err(NameError::NoFreeName(name.to_owned()))
}

#[derive(Debug, thiserror::Error)]
#[error("this drive can't store file permissions")]
pub struct NoPermissions;

pub fn is_script(path: &Path) -> bool {
    let mut start = [0u8; 2];
    if !fs::metadata(path).is_ok_and(|meta| meta.is_file()) {
        return false;
    }
    file_type::names_shell_script(path)
        || File::open(path)
            .and_then(|mut f| f.read_exact(&mut start))
            .is_ok_and(|()| start == *b"#!")
}

pub fn runnable_contents(path: &Path) -> bool {
    let mut start = [0u8; 4];
    File::open(path)
        .and_then(|mut f| f.read_exact(&mut start))
        .is_ok_and(|()| start == *b"\x7fELF" || start.starts_with(b"#!"))
}

pub fn is_executable(path: &Path) -> bool {
    owner_mode(path).is_some_and(|mode| mode & 0o100 != 0)
}

fn owner_mode(path: &Path) -> Option<u32> {
    native::mode(&fs::metadata(path).ok()?)
}

pub fn make_executable(path: &Path) -> io::Result<()> {
    let mode = native::mode(&fs::metadata(path)?).ok_or_else(|| io::Error::other(NoPermissions))?;
    let wanted = mode | ((mode & 0o444) >> 2) | 0o100;
    let permissions = native::with_mode(wanted).ok_or_else(|| io::Error::other(NoPermissions))?;
    fs::set_permissions(path, permissions)?;
    if is_executable(path) {
        Ok(())
    } else {
        Err(io::Error::other(NoPermissions))
    }
}

pub fn size_of(path: &Path, stopped: &dyn Fn() -> bool) -> io::Result<u64> {
    if stopped() {
        return Err(io::Error::other(Cancelled));
    }
    let meta = fs::symlink_metadata(path)?;
    if !meta.is_dir() {
        return Ok(if meta.is_file() { meta.len() } else { 0 });
    }
    fs::read_dir(path)?.try_fold(0, |total, entry| {
        Ok(total + size_of(&entry?.path(), stopped)?)
    })
}

pub fn copy(
    from: &Path,
    to: &Path,
    overwrite: bool,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
) -> io::Result<usize> {
    copy_checked(from, to, overwrite, progress, None)
}

fn copy_checked(
    from: &Path,
    to: &Path,
    overwrite: bool,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
    copied: Option<&mut Vec<(PathBuf, fs::Metadata)>>,
) -> io::Result<usize> {
    if is_inside(to, from) {
        return Err(IntoItself.into());
    }
    let mut made = Vec::new();
    copy_tree(from, to, overwrite, progress, copied, &mut made).inspect_err(|_| {
        if made.first().is_some_and(|(first, _)| first == to) {
            made.reverse();
            let _ = retire(&made);
        }
    })
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Moved {
    pub skipped: usize,
    pub left: bool,
}

pub fn move_to(
    from: &Path,
    to: &Path,
    overwrite: bool,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
) -> io::Result<Moved> {
    move_tracked(from, to, overwrite, progress, &mut false)
}

pub fn move_tracked(
    from: &Path,
    to: &Path,
    overwrite: bool,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
    changed: &mut bool,
) -> io::Result<Moved> {
    if overwrite {
        let source = fs::symlink_metadata(from)?;
        if let Ok(existing) = fs::symlink_metadata(to) {
            if existing.is_dir() && merges_into_itself(native::identity(&source, &existing))? {
                return Ok(Moved::default());
            }
            check_replaceable(&source, &existing)?;
            if existing.is_dir() {
                let mut moved = Moved::default();
                for entry in fs::read_dir(from)? {
                    let entry = entry?;
                    progress(0)?;
                    let child = move_tracked(
                        &entry.path(),
                        &to.join(entry.file_name()),
                        true,
                        progress,
                        changed,
                    )?;
                    moved.skipped += child.skipped;
                    moved.left |= child.left;
                }
                sync_folder(to)?;
                match fs::remove_dir(from) {
                    Err(err)
                        if err.kind() == io::ErrorKind::DirectoryNotEmpty
                            && moved != Moved::default() =>
                    {
                        moved.left = true;
                    }
                    result => result?,
                }
                return Ok(moved);
            }
        }
    }
    let renamed = if overwrite {
        fs::rename(from, to)
    } else {
        native::rename_no_replace(from, to)
    };
    match renamed {
        Err(err) if err.kind() == io::ErrorKind::CrossesDevices => {
            move_by_copy(from, to, overwrite, progress, changed)
        }
        result => result.map(|()| {
            *changed |= fs::symlink_metadata(from).is_err();
            Moved::default()
        }),
    }
}

fn move_by_copy(
    from: &Path,
    to: &Path,
    overwrite: bool,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
    changed: &mut bool,
) -> io::Result<Moved> {
    let mut copied = Vec::new();
    let skipped = copy_checked(from, to, overwrite, progress, Some(&mut copied))?;
    *changed = true;
    let left = retire(&copied)?;
    Ok(Moved { skipped, left })
}

fn retire(copied: &[(PathBuf, fs::Metadata)]) -> io::Result<bool> {
    for (path, was) in copied.iter().rev() {
        if was.is_dir()
            && !fs::symlink_metadata(path)
                .is_ok_and(|now| now.is_dir() && native::identity(was, &now) == Identity::Same)
        {
            return Ok(true);
        }
    }
    let mut left = false;
    for (path, was) in copied {
        let meta = match fs::symlink_metadata(path) {
            Err(err) if err.kind() == io::ErrorKind::NotFound => continue,
            result => result?,
        };
        if !unchanged(was, &meta) {
            left = true;
            continue;
        }
        let removed = if meta.is_dir() {
            fs::remove_dir(path)
        } else {
            fs::remove_file(path)
        };
        match removed {
            Err(err) if err.kind() == io::ErrorKind::DirectoryNotEmpty => left = true,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {}
            result => result?,
        }
    }
    Ok(left)
}

fn unchanged(was: &fs::Metadata, now: &fs::Metadata) -> bool {
    kept(native::identity(was, now), was, now)
}

fn kept(identity: Identity, was: &fs::Metadata, now: &fs::Metadata) -> bool {
    identity == Identity::Same
        && (!now.is_file()
            || (was.len() == now.len() && was.modified().ok() == now.modified().ok()))
}

fn check_replaceable(source: &fs::Metadata, existing: &fs::Metadata) -> io::Result<()> {
    match (source.is_dir(), existing.is_dir()) {
        (true, false) => Err(Clash::FileWithFolder.into()),
        (false, true) => Err(Clash::FolderWithFile.into()),
        _ => Ok(()),
    }
}

fn copy_tree(
    from: &Path,
    to: &Path,
    overwrite: bool,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
    mut copied: Option<&mut Vec<(PathBuf, fs::Metadata)>>,
    made: &mut Vec<(PathBuf, fs::Metadata)>,
) -> io::Result<usize> {
    progress(0)?;
    let meta = fs::symlink_metadata(from)?;
    if is_special(&meta) {
        return Ok(1);
    }
    let existing = if overwrite {
        fs::symlink_metadata(to).ok()
    } else {
        None
    };
    if let Some(existing) = &existing {
        check_replaceable(&meta, existing)?;
    }
    let skipped = if meta.is_dir() {
        if existing.is_none() {
            fs::create_dir(to)?;
            made.push((to.to_owned(), fs::symlink_metadata(to)?));
        }
        let mut skipped = 0;
        for entry in fs::read_dir(from)? {
            let entry = entry?;
            skipped += copy_tree(
                &entry.path(),
                &to.join(entry.file_name()),
                overwrite,
                progress,
                copied.as_deref_mut(),
                made,
            )?;
        }
        sync_folder(to)?;
        if existing.is_none() {
            keep_times(to, &meta);
            let _ = fs::set_permissions(to, meta.permissions());
        }
        skipped
    } else {
        if existing.is_some() {
            replace_via_part(to, |part| copy_leaf(from, part, &meta, progress))?;
        } else {
            copy_leaf(from, to, &meta, progress)?;
            if let Ok(written) = fs::symlink_metadata(to) {
                made.push((to.to_owned(), written));
            }
        }
        0
    };
    if let Some(copied) = copied {
        copied.push((from.to_owned(), meta));
    }
    Ok(skipped)
}

pub fn is_special(meta: &fs::Metadata) -> bool {
    !(meta.is_file() || meta.is_dir() || meta.is_symlink())
}

pub fn skipped_note(skipped: usize) -> String {
    match skipped {
        0 => String::new(),
        1 => " (skipped 1 special file)".to_owned(),
        n => format!(" (skipped {n} special files)"),
    }
}

fn copy_leaf(
    from: &Path,
    to: &Path,
    meta: &fs::Metadata,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
) -> io::Result<()> {
    if meta.is_symlink() {
        native::copy_symlink(from, to)
    } else {
        copy_file(from, to, meta, progress)
    }
}

fn copy_file(
    from: &Path,
    to: &Path,
    meta: &fs::Metadata,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
) -> io::Result<()> {
    let mut src = File::open(from)?;
    let mut dst = OpenOptions::new().write(true).create_new(true).open(to)?;
    write_copy(&mut src, &mut dst, meta, progress).inspect_err(|_| {
        let ours = dst.metadata().ok();
        drop(dst);
        if let (Some(ours), Ok(now)) = (ours, fs::symlink_metadata(to))
            && native::identity(&ours, &now) == Identity::Same
        {
            let _ = fs::remove_file(to);
        }
    })
}

fn write_copy(
    src: &mut File,
    dst: &mut File,
    meta: &fs::Metadata,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
) -> io::Result<()> {
    let mut buf = vec![0; COPY_BUFFER];
    loop {
        let n = src.read(&mut buf)?;
        if n == 0 {
            break;
        }
        dst.write_all(&buf[..n])?;
        progress(n as u64)?;
    }
    let _ = dst.set_permissions(meta.permissions());
    let _ = dst.set_times(times_of(meta));
    dst.sync_all()
}

fn times_of(meta: &fs::Metadata) -> fs::FileTimes {
    let mut times = fs::FileTimes::new();
    if let Ok(modified) = meta.modified() {
        times = times.set_modified(modified);
    }
    if let Ok(accessed) = meta.accessed() {
        times = times.set_accessed(accessed);
    }
    times
}

fn keep_times(folder: &Path, meta: &fs::Metadata) {
    if let Ok(dir) = File::open(folder) {
        let _ = dir.set_times(times_of(meta));
    }
}

#[cfg(test)]
mod tests;
