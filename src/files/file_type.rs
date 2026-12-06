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

impl FileType {
    pub fn may_run(self) -> bool {
        !matches!(
            self,
            Self::Document | Self::Image | Self::Video | Self::Audio | Self::Archive
        )
    }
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
