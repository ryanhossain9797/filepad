use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use zip::result::ZipError;
use zip::write::FullFileOptions;
use zip::{CompressionMethod, ExtraField, ZipArchive, ZipWriter};

const EXTENDED_TIMESTAMP: u16 = 0x5455;

use crate::files::ops::{self, Clash, Conflict};
use crate::platform::fs as native;

const COPY_BUFFER: usize = 1 << 20;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("not a readable Zip archive ({0})")]
    NotZip(ZipError),
    #[error("password-protected archives aren't supported yet")]
    Encrypted,
    #[error("something called {0} is already here")]
    Taken(String),
    #[error("{name}: {source}")]
    Entry { name: String, source: io::Error },
    #[error(transparent)]
    Clash(#[from] Clash),
    #[error(transparent)]
    Zip(#[from] ZipError),
    #[error(transparent)]
    Io(#[from] io::Error),
}

pub fn is_archive(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
}

pub fn size_of(archive: &Path) -> u64 {
    File::open(archive)
        .ok()
        .and_then(|f| ZipArchive::new(f).ok())
        .and_then(|zip| zip.decompressed_size())
        .map_or(0, |size| u64::try_from(size).unwrap_or(u64::MAX))
}

pub struct Extracted {
    pub folder: PathBuf,
    pub skipped_links: usize,
}

pub fn extract(
    archive: &Path,
    dir: &Path,
    conflict: Conflict,
    claim: &mut dyn FnMut(&Path),
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
) -> Result<Extracted, Error> {
    let overwrite = conflict.overwrites();
    let file = File::open(archive)?;
    let mut zip = ZipArchive::new(file).map_err(Error::NotZip)?;

    for i in 0..zip.len() {
        if zip.by_index_raw(i).is_ok_and(|entry| entry.encrypted()) {
            return Err(Error::Encrypted);
        }
    }

    let root = zip.root_dir(zip::read::root_dir_common_filter)?;
    let folder_name = match &root {
        Some(root) => root.as_os_str().to_owned(),
        None => archive.file_stem().unwrap_or_default().to_owned(),
    };
    let mut folder = dir.join(&folder_name);
    if conflict == Conflict::Rename {
        folder = ops::free_name(&folder);
    }
    let existed = match fs::symlink_metadata(&folder) {
        Ok(_) if !overwrite => {
            return Err(Error::Taken(folder_name.to_string_lossy().into_owned()));
        }
        Ok(meta) if !meta.is_dir() => return Err(Clash::FileWithFolder.into()),
        Ok(_) => true,
        Err(_) => false,
    };
    claim(&folder);
    if !existed {
        fs::create_dir(&folder)?;
    }

    let result = extract_entries(&mut zip, root.as_deref(), &folder, overwrite, progress);
    match result {
        Ok(skipped_links) => Ok(Extracted {
            folder,
            skipped_links,
        }),
        Err(err) => {
            if !existed {
                let _ = fs::remove_dir_all(&folder);
            }
            Err(err.into())
        }
    }
}

fn extract_entries(
    zip: &mut ZipArchive<File>,
    root: Option<&Path>,
    folder: &Path,
    overwrite: bool,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
) -> io::Result<usize> {
    let mut skipped_links = 0;
    let mut written = BTreeSet::from([folder.to_path_buf()]);
    for i in 0..zip.len() {
        progress(0)?;
        let mut entry = zip.by_index(i).map_err(io::Error::other)?;
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        if name.starts_with("__MACOSX") {
            continue;
        }
        let relative = match root {
            Some(root) => match name.strip_prefix(root) {
                Ok(rest) => rest.to_owned(),
                Err(_) => continue,
            },
            None => name,
        };
        if relative.as_os_str().is_empty() {
            continue;
        }
        let out = folder.join(&relative);

        written.extend(
            out.ancestors()
                .skip(1)
                .take_while(|a| a.starts_with(folder))
                .map(Path::to_path_buf),
        );
        if entry.is_dir() {
            make_dirs(folder, &relative)?;
            continue;
        }
        if entry.is_symlink() {
            skipped_links += 1;
            continue;
        }
        if let Some(parent) = relative.parent() {
            make_dirs(folder, parent)?;
        }
        match fs::symlink_metadata(&out) {
            Ok(existing) if overwrite => {
                if existing.is_dir() {
                    return Err(Clash::FolderWithFile.into());
                }
                ops::replace_via_part(&out, |part| write_entry(&mut entry, part, progress))?;
            }
            _ => write_entry(&mut entry, &out, progress)?,
        }
    }
    for folder in &written {
        ops::sync_folder(folder)?;
    }
    Ok(skipped_links)
}

fn make_dirs(folder: &Path, relative: &Path) -> io::Result<()> {
    let mut path = folder.to_path_buf();
    for part in relative.components() {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(meta) if meta.is_dir() => {}
            Ok(_) => return Err(Clash::FileWithFolder.into()),
            Err(_) => fs::create_dir(&path)?,
        }
    }
    Ok(())
}

fn write_entry(
    entry: &mut zip::read::ZipFile<'_, File>,
    out: &Path,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
) -> io::Result<()> {
    let mut writer = OpenOptions::new().write(true).create_new(true).open(out)?;
    let mut buf = vec![0; COPY_BUFFER];
    loop {
        let n = entry.read(&mut buf)?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n])?;
        progress(n as u64)?;
    }
    if let Some(permissions) = entry
        .unix_mode()
        .and_then(|mode| native::with_mode(mode & 0o777))
    {
        let _ = writer.set_permissions(permissions);
    }
    let stored_utc = entry.extra_data_fields().find_map(|field| match field {
        ExtraField::ExtendedTimestamp(times) => times.mod_time(),
        _ => None,
    });
    let modified = stored_utc
        .map(|secs| UNIX_EPOCH + std::time::Duration::from_secs(u64::from(secs)))
        .or_else(|| entry.last_modified().and_then(system_time));
    if let Some(modified) = modified {
        let _ = writer.set_times(fs::FileTimes::new().set_modified(modified));
    }
    writer.sync_all()
}

pub fn compress(
    items: &[PathBuf],
    to: &Path,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
) -> Result<usize, Error> {
    let file = OpenOptions::new().write(true).create_new(true).open(to)?;
    let mut zip = ZipWriter::new(file);
    let mut skipped = 0;
    let written = items
        .iter()
        .try_for_each(|item| {
            let name = item
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            skipped += add_entry(&mut zip, item, &name, progress)?;
            Ok::<_, Error>(())
        })
        .and_then(|()| Ok(zip.finish()?.sync_all()?));
    match written {
        Ok(()) => Ok(skipped),
        Err(err) => {
            let _ = fs::remove_file(to);
            Err(err)
        }
    }
}

fn add_entry(
    zip: &mut ZipWriter<File>,
    path: &Path,
    name: &str,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
) -> Result<usize, Error> {
    let at = |source: io::Error| Error::Entry {
        name: name.to_owned(),
        source,
    };
    progress(0)?;
    let meta = fs::symlink_metadata(path).map_err(at)?;
    if ops::is_special(&meta) {
        return Ok(1);
    }
    let mut options = FullFileOptions::default()
        .compression_method(CompressionMethod::Deflated)
        .large_file(meta.len() > u64::from(u32::MAX));
    if let Some(mode) = native::mode(&meta) {
        options = options.unix_permissions(mode & 0o777);
    }
    if let Ok(modified) = meta.modified() {
        if let Some(time) = zip_time(modified) {
            options = options.last_modified_time(time);
        }
        if let Some(secs) = modified
            .duration_since(UNIX_EPOCH)
            .ok()
            .and_then(|d| u32::try_from(d.as_secs()).ok())
        {
            let mut field = vec![1];
            field.extend_from_slice(&secs.to_le_bytes());
            options.add_extra_field(EXTENDED_TIMESTAMP, field, false)?;
        }
    }
    if meta.is_symlink() {
        let target = fs::read_link(path).map_err(at)?;
        zip.add_symlink(name, target.to_string_lossy(), options)?;
        Ok(0)
    } else if meta.is_dir() {
        zip.add_directory(name, options)?;
        let mut children: Vec<_> = fs::read_dir(path)
            .and_then(Iterator::collect::<io::Result<_>>)
            .map_err(at)?;
        children.sort_by_key(fs::DirEntry::file_name);
        let mut skipped = 0;
        for child in children {
            let child_name = format!("{name}/{}", child.file_name().to_string_lossy());
            skipped += add_entry(zip, &child.path(), &child_name, progress)?;
        }
        Ok(skipped)
    } else {
        let mut file = File::open(path).map_err(at)?;
        zip.start_file(name, options)?;
        let mut buf = vec![0; COPY_BUFFER];
        loop {
            let n = file.read(&mut buf).map_err(at)?;
            if n == 0 {
                return Ok(0);
            }
            zip.write_all(&buf[..n])?;
            progress(n as u64)?;
        }
    }
}

fn zip_time(time: SystemTime) -> Option<zip::DateTime> {
    let secs = time.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let (days, rest) = (secs / 86_400, secs % 86_400);
    let z = days as i64 + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    zip::DateTime::from_date_and_time(
        u16::try_from(year).ok()?,
        month as u8,
        day as u8,
        (rest / 3_600) as u8,
        (rest % 3_600 / 60) as u8,
        (rest % 60) as u8,
    )
    .ok()
}

fn system_time(time: zip::DateTime) -> Option<SystemTime> {
    let (year, month, day) = (
        i64::from(time.year()),
        i64::from(time.month()),
        i64::from(time.day()),
    );
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400
        + i64::from(time.hour()) * 3_600
        + i64::from(time.minute()) * 60
        + i64::from(time.second());
    Some(UNIX_EPOCH + std::time::Duration::from_secs(u64::try_from(secs).ok()?))
}

#[cfg(test)]
mod tests;
