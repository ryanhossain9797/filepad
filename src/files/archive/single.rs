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
    let blame = compression::blame(compression.label());
    let position = sink.measure_input();
    let mut stream = compression.open(archive, position).map_err(&blame)?;
    sink.file(name, &mut stream, native::mode(&meta), meta.modified().ok())
        .map_err(&blame)?;
    sink.check()?;
    Ok(())
}
