use std::io;
use std::path::Path;
use std::time::{Duration, UNIX_EPOCH};

use tar::{Archive, EntryType};

use super::compression::{self, Compression};
use super::{Error, Sink, enclosed};

pub(super) fn extract(
    archive: &Path,
    compression: Compression,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    let unreadable = |err: io::Error| Error::Unreadable("tar", err.to_string());
    let position = sink.measure_input();
    let stream = compression.open(archive, position).map_err(unreadable)?;
    let mut tar = Archive::new(stream);
    for entry in tar.entries().map_err(unreadable)? {
        sink.check()?;
        let mut entry = entry.map_err(unreadable)?;
        let Some(relative) = entry.path().ok().as_deref().and_then(enclosed) else {
            continue;
        };
        let header = entry.header();
        match header.entry_type() {
            EntryType::Directory => sink.folder(&relative)?,
            EntryType::Regular | EntryType::Continuous | EntryType::GNUSparse => {
                let mode = header.mode().ok();
                let modified = header
                    .mtime()
                    .ok()
                    .map(|secs| UNIX_EPOCH + Duration::from_secs(secs));
                sink.file(&relative, &mut entry, mode, modified)
                    .map_err(|err| {
                        if compression::garbled(&err) {
                            unreadable(err)
                        } else {
                            err.into()
                        }
                    })?;
            }
            EntryType::Symlink | EntryType::Link => sink.skip_link(),
            EntryType::Char | EntryType::Block | EntryType::Fifo => sink.skip_special(),
            _ => {}
        }
    }
    let _ = io::copy(&mut tar.into_inner(), &mut io::sink());
    sink.check()?;
    Ok(())
}
