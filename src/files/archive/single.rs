use std::fs;
use std::path::Path;

use super::compression::{self, Compression};
use super::{Error, Sink};
use crate::platform::fs as native;

pub(super) fn extract(
    archive: &Path,
    compression: Compression,
    name: &Path,
    sink: &mut Sink<'_>,
) -> Result<(), Error> {
    let meta = fs::metadata(archive)?;
    let unreadable = |err: std::io::Error| Error::Unreadable(compression.label(), err.to_string());
    let position = sink.measure_input();
    let mut stream = compression.open(archive, position).map_err(unreadable)?;
    sink.file(name, &mut stream, native::mode(&meta), meta.modified().ok())
        .map_err(|err| {
            if compression::garbled(&err) {
                unreadable(err)
            } else {
                err.into()
            }
        })?;
    sink.check()?;
    Ok(())
}
