use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use crate::files::entries::Entry;
use crate::files::file_type::{self, FileType};
use crate::files::{archive, picture};
use crate::platform::fs as native;

const SNIFF: u64 = 8 << 10;
const LAUNCHERS: [&str; 3] = ["desktop", "exe", "msi"];
const COMPOUND: &[u8] = &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub text: bool,
    pub media: bool,
    pub archive: bool,
    pub viewable: bool,
    pub program: bool,
    pub executable: Option<bool>,
    pub launcher: bool,
}

impl Facts {
    pub fn of(entry: &Entry) -> Self {
        let meta = fs::metadata(&entry.path).ok();
        let executable = meta
            .as_ref()
            .and_then(native::mode)
            .map(|mode| mode & 0o100 != 0);
        let start = meta
            .filter(fs::Metadata::is_file)
            .and_then(|_| read_start(&entry.path));
        match start {
            Some(start) if start.is_empty() => Self {
                text: true,
                ..Self::from_name(entry, executable)
            },
            Some(start) => Self::from_contents(entry, &start, executable),
            None => Self::from_name(entry, executable),
        }
    }

    fn from_contents(entry: &Entry, start: &[u8], executable: Option<bool>) -> Self {
        let path = &entry.path;
        let text = file_type::text(start);
        let program = start.starts_with(b"\x7fELF") || start.starts_with(b"#!");
        let windows = start.starts_with(b"MZ")
            || (start.starts_with(COMPOUND) && has_extension(path, &["msi"]));
        let archive = archive::holds_archive(path, start);
        let viewable = picture::viewable_contents(path, start);
        let known = text.is_some() || program || windows || archive || viewable;
        let media = match file_type::media(start) {
            Some(_) => true,
            None => !known && !start.starts_with(b"%PDF") && by_name_media(entry),
        };
        Self {
            text: text.is_some(),
            media,
            archive,
            viewable,
            program,
            executable,
            launcher: windows || text.is_some_and(desktop_entry),
        }
    }

    fn from_name(entry: &Entry, executable: Option<bool>) -> Self {
        Self {
            text: matches!(entry.file_type, FileType::Text | FileType::Code),
            media: by_name_media(entry),
            archive: archive::named_like_archive(&entry.path),
            viewable: entry.viewable(),
            program: false,
            executable,
            launcher: has_extension(&entry.path, &LAUNCHERS),
        }
    }
}

fn read_start(path: &Path) -> Option<Vec<u8>> {
    let mut start = Vec::new();
    File::open(path)
        .and_then(|file| file.take(SNIFF).read_to_end(&mut start))
        .ok()?;
    Some(start)
}

fn by_name_media(entry: &Entry) -> bool {
    matches!(entry.file_type, FileType::Video | FileType::Audio)
}

fn desktop_entry(text: &str) -> bool {
    text.lines()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with('#'))
        == Some("[Desktop Entry]")
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| extensions.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

#[cfg(test)]
mod tests;
