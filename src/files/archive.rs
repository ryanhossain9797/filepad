mod compression;
mod rar;
mod sevenz;
mod single;
mod tar;
mod zip;

use std::cell::Cell;
use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fs::{self, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use self::compression::Compression;
pub use self::zip::compress;
use crate::files::ops::{self, Clash, Conflict};
use crate::platform::fs as native;

const COPY_BUFFER: usize = 1 << 20;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not an archive Filepad can extract")]
    NotArchive,
    #[error("not a readable {0} archive ({1})")]
    Unreadable(&'static str, String),
    #[error("it needs a password")]
    NeedsPassword,
    #[error("wrong password")]
    WrongPassword,
    #[error("it's a later part of a multi-part archive, so extract its first part instead")]
    LaterPart,
    #[error("something called {0} is already here")]
    Taken(String),
    #[error("{name}: {source}")]
    Entry { name: String, source: io::Error },
    #[error(transparent)]
    Clash(#[from] Clash),
    #[error(transparent)]
    Zip(#[from] ::zip::result::ZipError),
    #[error(transparent)]
    Io(#[from] io::Error),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Format {
    Zip,
    SevenZ,
    Rar,
    Tar(Compression),
    Single(Compression),
}

const SUFFIXES: &[(&str, Format)] = &[
    (".zip", Format::Zip),
    (".7z", Format::SevenZ),
    (".rar", Format::Rar),
    (".cbr", Format::Rar),
    (".tar", Format::Tar(Compression::None)),
    (".tar.gz", Format::Tar(Compression::Gzip)),
    (".tgz", Format::Tar(Compression::Gzip)),
    (".tar.xz", Format::Tar(Compression::Xz)),
    (".txz", Format::Tar(Compression::Xz)),
    (".tar.bz2", Format::Tar(Compression::Bzip2)),
    (".tbz2", Format::Tar(Compression::Bzip2)),
    (".tbz", Format::Tar(Compression::Bzip2)),
    (".tar.zst", Format::Tar(Compression::Zstd)),
    (".tzst", Format::Tar(Compression::Zstd)),
    (".tar.lz", Format::Tar(Compression::Lzip)),
    (".tlz", Format::Tar(Compression::Lzip)),
    (".tar.lzma", Format::Tar(Compression::Lzma)),
    (".cbz", Format::Zip),
    (".cb7", Format::SevenZ),
    (".cbt", Format::Tar(Compression::None)),
    (".gz", Format::Single(Compression::Gzip)),
    (".xz", Format::Single(Compression::Xz)),
    (".bz2", Format::Single(Compression::Bzip2)),
    (".zst", Format::Single(Compression::Zstd)),
    (".lz", Format::Single(Compression::Lzip)),
    (".lzma", Format::Single(Compression::Lzma)),
];

fn format_of(path: &Path) -> Option<(Format, OsString)> {
    let name = path.file_name()?.as_encoded_bytes();
    let matches = SUFFIXES.iter().filter_map(|&(suffix, format)| {
        let stem = name.len().checked_sub(suffix.len()).filter(|&n| n > 0)?;
        name[stem..]
            .eq_ignore_ascii_case(suffix.as_bytes())
            .then_some((stem, format))
    });
    matches.min_by_key(|&(stem, _)| stem).map(|(stem, format)| {
        // SAFETY: `stem` splits the name's own encoded bytes right before an ASCII '.', which `from_encoded_bytes_unchecked` allows. ~keep
        let stem = unsafe { OsStr::from_encoded_bytes_unchecked(&name[..stem]) };
        (format, stem.to_owned())
    })
}

pub fn first_part_of(path: &Path) -> Option<PathBuf> {
    let (format, stem) = format_of(path)?;
    if format != Format::Rar {
        return None;
    }
    let name = path.file_name()?.as_encoded_bytes();
    let suffix = &name[stem.len()..];
    let first = rar::first_part_name(&stem, suffix)?;
    Some(path.with_file_name(first))
}

pub fn is_archive(path: &Path) -> bool {
    format_of(path).is_some()
}

pub fn size_of(archive: &Path, password: Option<&str>) -> u64 {
    match format_of(archive) {
        Some((Format::Zip, _)) => zip::size(archive),
        Some((Format::SevenZ, _)) => sevenz::size(archive, password),
        Some((Format::Rar, _)) => rar::size(archive, password),
        Some((Format::Tar(_) | Format::Single(_), _)) => {
            fs::metadata(archive).map_or(0, |meta| meta.len())
        }
        None => 0,
    }
}

pub struct Extracted {
    pub output: PathBuf,
    pub skipped_links: usize,
    pub skipped_special: usize,
}

pub fn extract(
    archive: &Path,
    dir: &Path,
    conflict: Conflict,
    password: Option<&str>,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
) -> Result<Extracted, Error> {
    let Some((format, mut stem)) = format_of(archive) else {
        return Err(Error::NotArchive);
    };
    let mut part_name = archive.file_name().unwrap_or_default().to_os_string();
    part_name.push(".filepad-part");
    let staging = ops::free_name(&dir.join(part_name));
    fs::create_dir(&staging)?;
    let result =
        unpack(format, archive, password, &staging, &mut stem, progress).and_then(|skipped| {
            let output = match format {
                Format::Single(_) => place_file(&staging.join(&stem), &stem, dir, conflict)?,
                _ => place(&staging, &stem, dir, conflict, progress)?,
            };
            Ok(Extracted {
                output,
                skipped_links: skipped.links,
                skipped_special: skipped.special,
            })
        });
    let _ = fs::remove_dir_all(&staging);
    result
}

fn unpack(
    format: Format,
    archive: &Path,
    password: Option<&str>,
    staging: &Path,
    stem: &mut OsString,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
) -> Result<Skipped, Error> {
    let mut sink = Sink::new(staging, progress);
    match format {
        Format::Zip => zip::extract(archive, password, &mut sink)?,
        Format::SevenZ => sevenz::extract(archive, password, &mut sink)?,
        Format::Rar => rar::extract(archive, password, stem, &mut sink)?,
        Format::Tar(compression) => tar::extract(archive, compression, &mut sink)?,
        Format::Single(compression) => {
            let name = Path::new(stem);
            if enclosed(name).as_deref() != Some(name) {
                return Err(Error::NotArchive);
            }
            single::extract(archive, compression, name, &mut sink)?;
        }
    }
    sink.finish()
}

fn place_file(
    content: &Path,
    stem: &OsStr,
    dir: &Path,
    conflict: Conflict,
) -> Result<PathBuf, Error> {
    let mut file = dir.join(stem);
    if conflict == Conflict::Rename {
        file = ops::free_name(&file);
    }
    let taken = || Error::Taken(stem.to_string_lossy().into_owned());
    match fs::symlink_metadata(&file) {
        Ok(_) if !conflict.overwrites() => return Err(taken()),
        Ok(meta) if meta.is_dir() => return Err(Clash::FolderWithFile.into()),
        Ok(_) => fs::rename(content, &file)?,
        Err(_) => rename_into(content, &file, taken)?,
    }
    Ok(file)
}

fn rename_into(content: &Path, to: &Path, taken: impl FnOnce() -> Error) -> Result<(), Error> {
    native::rename_no_replace(content, to).map_err(|err| {
        if err.kind() == io::ErrorKind::AlreadyExists {
            taken()
        } else {
            err.into()
        }
    })
}

fn place(
    staging: &Path,
    stem: &OsStr,
    dir: &Path,
    conflict: Conflict,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
) -> Result<PathBuf, Error> {
    let entries: Vec<_> = fs::read_dir(staging)?.collect::<io::Result<_>>()?;
    let (content, name) = match entries.as_slice() {
        [only] if only.file_type()?.is_dir() => (only.path(), only.file_name()),
        _ => (staging.to_path_buf(), stem.to_owned()),
    };
    let mut folder = dir.join(&name);
    if conflict == Conflict::Rename {
        folder = ops::free_name(&folder);
    }
    let taken = || Error::Taken(name.to_string_lossy().into_owned());
    if folder == staging {
        return Err(taken());
    }
    match fs::symlink_metadata(&folder) {
        Ok(_) if !conflict.overwrites() => return Err(taken()),
        Ok(meta) if !meta.is_dir() => return Err(Clash::FileWithFolder.into()),
        Ok(_) => {
            ops::move_to(&content, &folder, true, progress)?;
        }
        Err(_) => rename_into(&content, &folder, taken)?,
    }
    Ok(folder)
}

#[derive(Default)]
struct Skipped {
    links: usize,
    special: usize,
}

enum Meter {
    Output,
    Input(Rc<Cell<u64>>, u64),
}

struct Sink<'a> {
    root: &'a Path,
    progress: &'a mut dyn FnMut(u64) -> io::Result<()>,
    meter: Meter,
    folders: BTreeSet<PathBuf>,
    skipped: Skipped,
}

impl<'a> Sink<'a> {
    fn new(root: &'a Path, progress: &'a mut dyn FnMut(u64) -> io::Result<()>) -> Self {
        Self {
            root,
            progress,
            meter: Meter::Output,
            folders: BTreeSet::from([root.to_path_buf()]),
            skipped: Skipped::default(),
        }
    }

    fn measure_input(&mut self) -> Rc<Cell<u64>> {
        let position = Rc::new(Cell::new(0));
        self.meter = Meter::Input(Rc::clone(&position), 0);
        position
    }

    fn report(&mut self, written: u64) -> io::Result<()> {
        let n = match &mut self.meter {
            Meter::Output => written,
            Meter::Input(position, reported) => {
                let now = position.get();
                let n = now.saturating_sub(*reported);
                *reported = now;
                n
            }
        };
        (self.progress)(n)
    }

    fn check(&mut self) -> io::Result<()> {
        self.report(0)
    }

    fn skip_link(&mut self) {
        self.skipped.links += 1;
    }

    fn skip_special(&mut self) {
        self.skipped.special += 1;
    }

    fn folder(&mut self, relative: &Path) -> io::Result<()> {
        let mut path = self.root.to_path_buf();
        for part in relative.components() {
            path.push(part);
            match fs::symlink_metadata(&path) {
                Ok(meta) if meta.is_dir() => {}
                Ok(_) => return Err(Clash::FileWithFolder.into()),
                Err(_) => {
                    fs::create_dir(&path)?;
                    self.folders.insert(path.clone());
                }
            }
        }
        Ok(())
    }

    fn file(
        &mut self,
        relative: &Path,
        data: &mut dyn Read,
        mode: Option<u32>,
        modified: Option<SystemTime>,
    ) -> io::Result<()> {
        if let Some(parent) = relative.parent() {
            self.folder(parent)?;
        }
        let out = self.root.join(relative);
        match fs::symlink_metadata(&out) {
            Ok(meta) if meta.is_dir() => return Err(Clash::FolderWithFile.into()),
            Ok(_) => fs::remove_file(&out)?,
            Err(_) => {}
        }
        let mut writer = OpenOptions::new().write(true).create_new(true).open(&out)?;
        let mut buf = vec![0; COPY_BUFFER];
        loop {
            let n = data.read(&mut buf)?;
            if n == 0 {
                break;
            }
            writer.write_all(&buf[..n])?;
            self.report(n as u64)?;
        }
        if let Some(permissions) = mode.and_then(|mode| native::with_mode(mode & 0o777)) {
            let _ = writer.set_permissions(permissions);
        }
        if let Some(modified) = modified {
            let _ = writer.set_times(fs::FileTimes::new().set_modified(modified));
        }
        writer.sync_all()
    }

    fn finish(self) -> Result<Skipped, Error> {
        for folder in &self.folders {
            ops::sync_folder(folder)?;
        }
        Ok(self.skipped)
    }
}

struct Watched<'r> {
    inner: &'r mut dyn Read,
    failed: bool,
}

impl<'r> Watched<'r> {
    fn new(inner: &'r mut dyn Read) -> Self {
        Self {
            inner,
            failed: false,
        }
    }

    fn blame(&self, err: io::Error, password: Option<&str>) -> Error {
        if self.failed && compression::garbled(&err) && password.is_some() {
            Error::WrongPassword
        } else {
            err.into()
        }
    }
}

impl Read for Watched<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.inner.read(buf).inspect_err(|_| self.failed = true)
    }
}

fn enclosed(name: &Path) -> Option<PathBuf> {
    let mut relative = PathBuf::new();
    for component in name.components() {
        match component {
            Component::Normal(part) => relative.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    let first = relative.components().next()?;
    (first.as_os_str() != "__MACOSX").then_some(relative)
}

#[cfg(test)]
mod tests;
