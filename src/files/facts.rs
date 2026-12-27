use std::fs::File;
use std::io::Read;
use std::path::Path;

use crate::files::entries::{Entry, Object};
use crate::files::file_type::{self, FileType};
use crate::files::{archive, picture};

const SNIFF: u64 = 8 << 10;
const LAUNCHERS: [&str; 3] = ["desktop", "exe", "msi"];
const COMPOUND: &[u8] = &[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    pub regular: bool,
    pub text: bool,
    pub media: bool,
    pub archive: bool,
    pub viewable: bool,
    pub program: bool,
    pub executable: Option<bool>,
    pub launcher: bool,
}

impl Facts {
    pub fn runs(self) -> bool {
        self.regular && self.program && self.executable == Some(true)
    }

    pub fn of(entry: &Entry, alone: bool) -> Self {
        let start = (alone && entry.sniff)
            .then(|| read_start(&entry.path))
            .flatten();
        match start {
            Some(start) if !start.is_empty() => Self::from_contents(entry, &start),
            _ => Self::from_name(entry),
        }
    }

    fn from_contents(entry: &Entry, start: &[u8]) -> Self {
        let path = &entry.path;
        let text = file_type::text(start);
        let windows = start.starts_with(b"MZ")
            || (start.starts_with(COMPOUND) && has_extension(path, &["msi"]));
        Self {
            regular: entry.object == Object::Regular,
            text: text.is_some(),
            media: file_type::media(start).is_some(),
            archive: archive::holds_archive(path, start),
            viewable: picture::viewable_contents(path, start),
            program: start.starts_with(b"\x7fELF") || start.starts_with(b"#!"),
            executable: entry.executable,
            launcher: windows || text.is_some_and(desktop_entry),
        }
    }

    pub fn from_name(entry: &Entry) -> Self {
        let path = &entry.path;
        let file_type = FileType::of(path, false);
        Self {
            regular: entry.object == Object::Regular,
            text: matches!(file_type, FileType::Text | FileType::Code)
                || file_type::says_nothing(path),
            media: matches!(file_type, FileType::Video | FileType::Audio)
                || has_extension(path, &["ts"]),
            archive: archive::named_like_archive(path),
            viewable: entry.viewable(),
            program: entry.runnable
                || (entry.executable != Some(true) && file_type::names_program(path)),
            executable: entry.executable,
            launcher: has_extension(path, &LAUNCHERS),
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
