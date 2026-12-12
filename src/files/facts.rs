use std::fs;
use std::path::Path;

use crate::files::entries::Entry;
use crate::files::file_type::FileType;
use crate::files::{archive, ops};
use crate::platform::fs as native;

const LAUNCHERS: [&str; 3] = ["desktop", "exe", "msi"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub file_type: FileType,
    pub archive: bool,
    pub viewable: bool,
    pub program: bool,
    pub executable: Option<bool>,
    pub launcher: bool,
}

impl Facts {
    pub fn of(entry: &Entry) -> Self {
        let mode = fs::metadata(&entry.path)
            .ok()
            .and_then(|meta| native::mode(&meta));
        Self {
            file_type: entry.file_type,
            archive: archive::is_archive(&entry.path),
            viewable: entry.viewable(),
            program: ops::runnable_contents(&entry.path),
            executable: mode.map(|mode| mode & 0o100 != 0),
            launcher: launcher(&entry.path),
        }
    }
}

fn launcher(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| LAUNCHERS.iter().any(|l| ext.eq_ignore_ascii_case(l)))
}

#[cfg(test)]
mod tests;
