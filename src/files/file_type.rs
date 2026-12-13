use std::path::Path;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileType {
    Text,
    Code,
    Document,
    Image,
    Video,
    Audio,
    Archive,
    Executable,
    Other,
}

const TYPES: &[(FileType, &[&str])] = &[
    (
        FileType::Text,
        &[
            "txt", "md", "markdown", "rst", "log", "csv", "tsv", "nfo", "srt", "vtt", "ass", "ssa",
            "sub", "lrc",
        ],
    ),
    (
        FileType::Code,
        &[
            "rs", "py", "sh", "bash", "zsh", "fish", "js", "mjs", "ts", "jsx", "tsx", "c", "h",
            "cc", "cpp", "hpp", "cs", "java", "kt", "go", "rb", "php", "lua", "pl", "swift", "nix",
            "json", "toml", "yaml", "yml", "xml", "html", "htm", "css", "scss", "ini", "cfg",
            "conf", "sql", "lock", "desktop", "vdf",
        ],
    ),
    (
        FileType::Document,
        &[
            "pdf", "epub", "mobi", "djvu", "doc", "docx", "odt", "rtf", "xls", "xlsx", "ods",
            "ppt", "pptx", "odp", "cbz", "cbr", "cb7", "cbt",
        ],
    ),
    (
        FileType::Image,
        &[
            "png", "jpg", "jpeg", "gif", "webp", "bmp", "svg", "svgz", "ico", "tif", "tiff",
            "avif", "heic", "heif", "jxl",
        ],
    ),
    (
        FileType::Video,
        &[
            "mp4", "mkv", "webm", "avi", "mov", "m4v", "wmv", "flv", "mpg", "mpeg", "m2ts", "3gp",
            "ogv",
        ],
    ),
    (
        FileType::Audio,
        &[
            "mp3", "flac", "ogg", "oga", "opus", "wav", "m4a", "aac", "wma", "aiff", "aif", "mka",
        ],
    ),
    (
        FileType::Archive,
        &[
            "zip", "7z", "rar", "tar", "gz", "tgz", "xz", "txz", "bz2", "tbz", "tbz2", "zst",
            "tzst", "lz", "tlz", "lzma", "iso",
        ],
    ),
    (
        FileType::Executable,
        &["appimage", "exe", "msi", "bat", "x86_64", "run", "bin"],
    ),
];

const TWO_MEANINGS: [&str; 4] = ["ts", "sub", "vdf", "bin"];
const PROGRAMS: [&str; 11] = [
    "sh", "bash", "zsh", "fish", "py", "pl", "rb", "lua", "appimage", "run", "x86_64",
];
const SHELL_SCRIPTS: [&str; 2] = ["sh", "bash"];

fn extension(path: &Path) -> Option<String> {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
}

pub fn says_nothing(path: &Path) -> bool {
    extension(path).is_none_or(|ext| TWO_MEANINGS.contains(&ext.as_str()))
        || FileType::of(path, false) == FileType::Other
}

pub fn names_program(path: &Path) -> bool {
    extension(path).is_some_and(|ext| PROGRAMS.contains(&ext.as_str()))
}

pub fn names_shell_script(path: &Path) -> bool {
    extension(path).is_some_and(|ext| SHELL_SCRIPTS.contains(&ext.as_str()))
}

pub fn text(start: &[u8]) -> Option<&str> {
    if start.contains(&0) {
        return None;
    }
    match std::str::from_utf8(start) {
        Ok(text) => Some(text),
        Err(err) if err.error_len().is_none() => {
            std::str::from_utf8(&start[..err.valid_up_to()]).ok()
        }
        Err(_) => None,
    }
}

pub fn media(start: &[u8]) -> Option<FileType> {
    let at = |offset: usize, magic: &[u8]| start.get(offset..offset + magic.len()) == Some(magic);
    let riff = |kind: &[u8]| at(0, b"RIFF") && at(8, kind);
    let ts = start.first() == Some(&0x47) && start.get(188) == Some(&0x47);
    let mpeg_audio = start.len() >= 2
        && start[0] == 0xFF
        && matches!(start[1], 0xF1 | 0xF9 | 0xFB | 0xF3 | 0xF2);
    let image_brand = [
        b"heic", b"heix", b"hevc", b"heim", b"heis", b"mif1", b"msf1", b"avif", b"avis",
    ]
    .iter()
    .any(|brand| at(8, *brand));
    Some(match start {
        _ if at(4, b"ftyp") && image_brand => return None,
        _ if at(4, b"ftypM4A") || at(4, b"ftypM4B") => FileType::Audio,
        _ if at(4, b"ftyp") => FileType::Video,
        _ if at(0, &[0x1A, 0x45, 0xDF, 0xA3]) => FileType::Video,
        _ if riff(b"AVI ") => FileType::Video,
        _ if at(0, b"FLV") || at(0, &[0, 0, 1, 0xBA]) || ts => FileType::Video,
        _ if at(0, &[0x30, 0x26, 0xB2, 0x75, 0x8E, 0x66, 0xCF, 0x11]) => FileType::Video,
        _ if riff(b"WAVE") || (at(0, b"FORM") && at(8, b"AIF")) => FileType::Audio,
        _ if at(0, b"OggS") || at(0, b"fLaC") || at(0, b"ID3") || mpeg_audio => FileType::Audio,
        _ => return None,
    })
}

impl FileType {
    pub fn of(path: &Path, executable: bool) -> Self {
        let by_extension = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(str::to_ascii_lowercase)
            .and_then(|ext| {
                TYPES
                    .iter()
                    .find(|(_, extensions)| extensions.contains(&ext.as_str()))
                    .map(|&(file_type, _)| file_type)
            });
        match by_extension {
            Some(file_type) => file_type,
            None if executable && path.extension().is_none() => Self::Executable,
            None => Self::Other,
        }
    }
}

#[cfg(test)]
mod tests;
