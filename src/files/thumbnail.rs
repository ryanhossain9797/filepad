use std::fmt::Write as _;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use image::codecs::png::PngDecoder;
use image::{DynamicImage, Limits, RgbaImage};
use md5::{Digest, Md5};

use crate::files::{frame, ops, picture, uri};
use crate::platform::fs as native;

pub const SIZE: u32 = 128;
const CACHED_ALLOC: u64 = 4 << 20;
pub fn file_for(cache: &Path, uri: &str) -> PathBuf {
    let hash = Md5::digest(uri.as_bytes());
    let mut name = String::with_capacity(36);
    for byte in hash {
        let _ = write!(name, "{byte:02x}");
    }
    cache.join("normal").join(name + ".png")
}

fn seconds(modified: SystemTime) -> String {
    modified
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
        .to_string()
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Source {
    Picture,
    Video,
}

impl Source {
    fn make(self, path: &Path) -> Result<RgbaImage, String> {
        match self {
            Source::Picture => picture::decode(path, SIZE)
                .map(|picture| picture.image)
                .map_err(|err| err.to_string()),
            Source::Video => frame::grab(path, SIZE).map_err(|err| err.to_string()),
        }
    }
}

pub fn load_or_make(
    path: &Path,
    modified: SystemTime,
    cache: Option<&Path>,
    source: Source,
) -> Result<RgbaImage, String> {
    let cache = cache.filter(|cache| !path.starts_with(cache));
    let (uri, mtime) = (uri::encode(path), seconds(modified));
    let file = cache.map(|cache| file_for(cache, &uri));
    if let Some(image) = file.as_deref().and_then(|file| cached(file, &uri, &mtime)) {
        return Ok(image);
    }
    let image = source.make(path)?;
    if let Some(file) = &file {
        let _ = save(file, &image, &uri, &mtime);
    }
    Ok(image)
}

fn cached(file: &Path, uri: &str, mtime: &str) -> Option<RgbaImage> {
    let mut file = File::open(file).ok()?;
    let reader = png::Decoder::new(BufReader::new(&file)).read_info().ok()?;
    let info = reader.info();
    let text = &info.uncompressed_latin1_text;
    let has = |key: &str, value: &str| text.iter().any(|t| t.keyword == key && t.text == value);
    if !has("Thumb::URI", uri) || !has("Thumb::MTime", mtime) || info.width.max(info.height) > SIZE
    {
        return None;
    }
    drop(reader);
    file.seek(SeekFrom::Start(0)).ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(SIZE);
    limits.max_image_height = Some(SIZE);
    limits.max_alloc = Some(CACHED_ALLOC);
    let decoder = PngDecoder::with_limits(BufReader::new(file), limits).ok()?;
    DynamicImage::from_decoder(decoder)
        .ok()
        .map(DynamicImage::into_rgba8)
}

fn save(file: &Path, image: &RgbaImage, uri: &str, mtime: &str) -> io::Result<()> {
    let folder = file.parent().unwrap_or(file);
    fs::create_dir_all(folder)?;
    if let Some(private) = native::with_mode(0o700) {
        let _ = fs::set_permissions(folder, private.clone());
        if let Some(root) = folder.parent() {
            let _ = fs::set_permissions(root, private);
        }
    }
    ops::replace_via_part(file, |part| {
        let mut encoder = png::Encoder::new(
            BufWriter::new(File::create(part)?),
            image.width(),
            image.height(),
        );
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        for (key, value) in [
            ("Thumb::URI", uri),
            ("Thumb::MTime", mtime),
            ("Software", "Filepad"),
        ] {
            encoder
                .add_text_chunk(key.to_owned(), value.to_owned())
                .map_err(io::Error::other)?;
        }
        let mut writer = encoder.write_header().map_err(io::Error::other)?;
        writer
            .write_image_data(image.as_raw())
            .map_err(io::Error::other)?;
        writer.finish().map_err(io::Error::other)?;
        if let Some(private) = native::with_mode(0o600) {
            fs::set_permissions(part, private)?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests;
