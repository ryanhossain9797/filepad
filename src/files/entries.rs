use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::files::file_type::{self, FileType};
use crate::files::ops;
use crate::files::picture;
use crate::platform::fs as native;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Parent,
    Folder,
    File,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Object {
    Regular,
    Folder,
    Special,
    Unknown,
}

impl Object {
    fn of(meta: Option<&fs::Metadata>) -> Self {
        match meta {
            None => Self::Unknown,
            Some(meta) if meta.is_file() => Self::Regular,
            Some(meta) if meta.is_dir() => Self::Folder,
            Some(_) => Self::Special,
        }
    }
}

#[derive(Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub hidden: bool,
    pub kind: Kind,
    pub object: Object,
    pub file_type: FileType,
    pub size: u64,
    pub runnable: bool,
    pub executable: Option<bool>,
    pub sniff: bool,
    pub modified: Option<SystemTime>,
}

impl Entry {
    pub fn viewable(&self) -> bool {
        self.kind == Kind::File && picture::viewable(&self.path)
    }

    pub fn parent(path: PathBuf) -> Self {
        Self {
            path,
            name: "back ../".to_owned(),
            hidden: false,
            kind: Kind::Parent,
            object: Object::Folder,
            file_type: FileType::Other,
            size: 0,
            runnable: false,
            executable: None,
            sniff: false,
            modified: None,
        }
    }
}

pub fn load_dir(dir: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = read_entries(dir)?;
    if let Some(parent) = dir.parent() {
        entries.insert(0, Entry::parent(parent.to_owned()));
    }
    Ok(entries)
}

fn read_entries(dir: &Path) -> io::Result<Vec<Entry>> {
    let local = native::is_local(dir);
    let mut entries: Vec<Entry> = fs::read_dir(dir)?
        .filter_map(Result::ok)
        .map(|e| {
            let (path, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
            let meta = fs::metadata(&path).ok();
            let executable = meta
                .as_ref()
                .is_some_and(|m| native::is_executable(&path, m));
            let file_type = FileType::of(&path, executable);
            let object = Object::of(meta.as_ref());
            let regular = object == Object::Regular;
            let sniff = regular
                && file_type::says_nothing(&path)
                && if e.file_type().is_ok_and(|t| t.is_symlink()) {
                    native::is_local(&path)
                } else {
                    local
                };
            let owner = meta
                .as_ref()
                .and_then(native::mode)
                .map(|mode| mode & 0o100 != 0);
            let runnable = regular
                && owner == Some(true)
                && (file_type::names_program(&path) || (sniff && ops::runnable_contents(&path)));
            Entry {
                file_type,
                path,
                hidden: native::is_hidden(&name, meta.as_ref()),
                name,
                kind: if object == Object::Folder {
                    Kind::Folder
                } else {
                    Kind::File
                },
                object,
                size: meta.as_ref().map_or(0, fs::Metadata::len),
                runnable,
                executable: owner,
                sniff,
                modified: meta.and_then(|m| m.modified().ok()),
            }
        })
        .collect();
    entries.sort_by_cached_key(|e| (e.kind, e.hidden, e.name.to_lowercase()));
    Ok(entries)
}

pub fn summary<'a>(entries: impl IntoIterator<Item = &'a Entry>) -> String {
    let (mut folders, mut files) = (0, 0);
    for entry in entries {
        match entry.kind {
            Kind::Folder => folders += 1,
            Kind::File => files += 1,
            Kind::Parent => {}
        }
    }
    let count =
        |n: usize, one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
    match (folders, files) {
        (0, files) => count(files, "file", "files"),
        (folders, 0) => count(folders, "folder", "folders"),
        (folders, files) => format!(
            "{}, {}",
            count(folders, "folder", "folders"),
            count(files, "file", "files")
        ),
    }
}

pub fn items(n: usize) -> String {
    if n == 1 {
        "1 item".to_owned()
    } else {
        format!("{n} items")
    }
}

pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{size:.1} {}", UNITS[unit])
    }
}
