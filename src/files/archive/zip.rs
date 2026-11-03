use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zip::result::ZipError;
use zip::write::FullFileOptions;
use zip::{CompressionMethod, ExtraField, ZipArchive, ZipWriter};

use super::{COPY_BUFFER, Error, Sink, Watched, enclosed};
use crate::files::ops;
use crate::platform::fs as native;

const EXTENDED_TIMESTAMP: u16 = 0x5455;

pub(super) fn size(archive: &Path) -> u64 {
    File::open(archive)
        .ok()
        .and_then(|f| ZipArchive::new(f).ok())
        .and_then(|zip| zip.decompressed_size())
        .map_or(0, |size| u64::try_from(size).unwrap_or(u64::MAX))
}

pub(super) fn extract(
    archive: &Path,
    password: Option<&str>,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    let mut zip = ZipArchive::new(File::open(archive)?)
        .map_err(|err| Error::Unreadable("Zip", err.to_string()))?;
    let encrypted = (0..zip.len()).any(|i| zip.by_index_raw(i).is_ok_and(|e| e.encrypted()));
    if encrypted && password.is_none() {
        return Err(Error::NeedsPassword);
    }
    for i in 0..zip.len() {
        sink.check()?;
        let entry = match password {
            Some(password) if encrypted => zip.by_index_decrypt(i, password.as_bytes()),
            _ => zip.by_index(i),
        };
        let mut entry = entry.map_err(|err| match err {
            ZipError::InvalidPassword => Error::WrongPassword,
            ZipError::UnsupportedArchive(ZipError::PASSWORD_REQUIRED) => Error::NeedsPassword,
            err => Error::Zip(err),
        })?;
        let Some(relative) = entry.enclosed_name().as_deref().and_then(enclosed) else {
            continue;
        };
        if entry.is_dir() {
            sink.folder(&relative)?;
        } else if entry.is_symlink() {
            sink.skip_link();
        } else {
            let mode = entry.unix_mode();
            let modified = modified(&entry);
            let password = password.filter(|_| entry.encrypted());
            let mut data = Watched::new(&mut entry);
            sink.file(&relative, &mut data, mode, modified)
                .map_err(|err| data.blame(err, password))?;
        }
    }
    Ok(())
}

fn modified(entry: &zip::read::ZipFile<'_, File>) -> Option<SystemTime> {
    let stored_utc = entry.extra_data_fields().find_map(|field| match field {
        ExtraField::ExtendedTimestamp(times) => times.mod_time(),
        _ => None,
    });
    stored_utc
        .map(|secs| UNIX_EPOCH + Duration::from_secs(u64::from(secs)))
        .or_else(|| entry.last_modified().and_then(system_time))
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

pub(super) fn zip_time(time: SystemTime) -> Option<zip::DateTime> {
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
    Some(UNIX_EPOCH + Duration::from_secs(u64::try_from(secs).ok()?))
}
