use std::fs::File;
use std::path::Path;
use std::time::SystemTime;

use sevenz_rust2::{Archive, ArchiveReader, Password};

use super::{Error, Sink, Watched, enclosed};

const UNIX_EXTENSION: u32 = 0x8000;
const FILE_TYPE: u32 = 0o170_000;
const SYMLINK: u32 = 0o120_000;

fn password_of(password: Option<&str>) -> Password {
    password.map_or_else(Password::empty, Password::new)
}

pub(super) fn size(archive: &Path, password: Option<&str>) -> u64 {
    Archive::open_with_password(archive, &password_of(password))
        .map_or(0, |archive| archive.files.iter().map(|f| f.size).sum())
}

fn failure(err: sevenz_rust2::Error, password: Option<&str>) -> Error {
    match err {
        sevenz_rust2::Error::PasswordRequired => Error::NeedsPassword,
        sevenz_rust2::Error::MaybeBadPassword(_)
        | sevenz_rust2::Error::ChecksumVerificationFailed
            if password.is_some() =>
        {
            Error::WrongPassword
        }
        err => Error::Unreadable("7z", err.to_string()),
    }
}

pub(super) fn extract(
    archive: &Path,
    password: Option<&str>,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    let mut reader = ArchiveReader::new(File::open(archive)?, password_of(password)).map_err(
        |err| match err {
            sevenz_rust2::Error::PasswordRequired => Error::NeedsPassword,
            _ if password.is_some() => Error::WrongPassword,
            err => Error::Unreadable("7z", err.to_string()),
        },
    )?;
    let mut stopped = None;
    let walked = reader.for_each_entries(|entry, data| {
        let step = (|| {
            sink.check()?;
            if entry.is_anti_item() {
                return Ok(());
            }
            let Some(relative) = enclosed(Path::new(&entry.name().replace('\\', "/"))) else {
                return Ok(());
            };
            let attributes = entry.windows_attributes();
            let mode = (attributes & UNIX_EXTENSION != 0).then_some(attributes >> 16);
            if entry.is_directory() {
                sink.folder(&relative)?;
            } else if mode.is_some_and(|mode| mode & FILE_TYPE == SYMLINK) {
                sink.skip_link();
            } else {
                let modified = entry
                    .has_last_modified_date
                    .then(|| SystemTime::from(entry.last_modified_date()));
                let mut data = Watched::new(data);
                sink.file(&relative, &mut data, mode, modified)
                    .map_err(|err| data.blame(err, password))?;
            }
            Ok(())
        })();
        match step {
            Ok(()) => Ok(true),
            Err(err) => {
                stopped = Some(err);
                Ok(false)
            }
        }
    });
    if let Some(err) = stopped {
        return Err(err);
    }
    walked.map_err(|err| failure(err, password))
}
