use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::Path;

use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader, Limits, RgbaImage};
use jxl_oxide::integration::JxlDecoder;

use crate::files::file_type;

mod svg;

const RASTER: [&str; 10] = [
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "ico", "jxl",
];
const VECTOR: [&str; 2] = ["svg", "svgz"];
const JXL_CODESTREAM: &[u8] = &[0xFF, 0x0A];
const JXL_CONTAINER: &[u8] = &[
    0, 0, 0, 0x0C, b'J', b'X', b'L', b' ', 0x0D, 0x0A, 0x87, 0x0A,
];
const DECODED: [ImageFormat; 7] = [
    ImageFormat::Png,
    ImageFormat::Jpeg,
    ImageFormat::Gif,
    ImageFormat::WebP,
    ImageFormat::Bmp,
    ImageFormat::Tiff,
    ImageFormat::Ico,
];
const GZIP: &[u8] = &[0x1F, 0x8B];
const MAX_SIDE: u32 = 16_384;
const MAX_ALLOC: u64 = 512 << 20;
const JXL_MAX_ALLOC: u64 = 2 << 30;
const JXL_MAX_PIXELS: u64 = 8192 * 6144;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("it's too large to view")]
    TooLarge,
    #[error("it isn't a regular file")]
    NotAFile,
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("it isn't a readable image ({0})")]
    Unreadable(String),
}

impl From<image::ImageError> for Error {
    fn from(err: image::ImageError) -> Self {
        match err {
            image::ImageError::Limits(_) => Error::TooLarge,
            image::ImageError::IoError(err) => Error::Io(err),
            other => Error::Unreadable(other.to_string()),
        }
    }
}

pub struct Picture {
    pub image: RgbaImage,
    pub width: u32,
    pub height: u32,
}

fn has_extension(path: &Path, extensions: &[&str]) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| extensions.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

pub fn viewable(path: &Path) -> bool {
    has_extension(path, &RASTER) || has_extension(path, &VECTOR)
}

fn raster(start: &[u8]) -> bool {
    start.starts_with(JXL_CODESTREAM)
        || start.starts_with(JXL_CONTAINER)
        || image::guess_format(start).is_ok_and(|format| DECODED.contains(&format))
}

fn svg(path: &Path, start: &[u8]) -> bool {
    if start.starts_with(GZIP) {
        return has_extension(path, &["svgz"]);
    }
    let Some(text) = file_type::text(start) else {
        return false;
    };
    svg_root(text.trim_start_matches('\u{feff}')) || has_extension(path, &VECTOR)
}

fn svg_root(mut text: &str) -> bool {
    loop {
        text = text.trim_start();
        let end = if text.starts_with("<?") {
            text.find("?>").map(|at| at + 2)
        } else if text.starts_with("<!--") {
            text.find("-->").map(|at| at + 3)
        } else if text.starts_with("<!") {
            let close = text.find('>');
            match text.find('[') {
                Some(open) if close.is_none_or(|close| open < close) => {
                    text.find("]>").map(|at| at + 2)
                }
                _ => close.map(|at| at + 1),
            }
        } else {
            let rest = text.strip_prefix("<svg").unwrap_or_default();
            return rest.starts_with(|c: char| c.is_whitespace() || c == '>' || c == '/');
        };
        match end {
            Some(end) => text = &text[end..],
            None => return false,
        }
    }
}

pub fn viewable_contents(path: &Path, start: &[u8]) -> bool {
    raster(start) || svg(path, start)
}

fn limits(max_alloc: u64) -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(max_alloc);
    limits
}

pub fn decode(path: &Path, max_side: u32) -> Result<Picture, Error> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(Error::NotAFile);
    }
    let mut file = BufReader::new(File::open(path)?);
    let start = file.fill_buf()?;
    if !raster(start) && svg(path, start) {
        return svg::render(path, max_side.min(MAX_SIDE));
    }
    let (decoder, orientation): (Box<dyn ImageDecoder>, _) =
        if start.starts_with(JXL_CODESTREAM) || start.starts_with(JXL_CONTAINER) {
            let mut decoder = JxlDecoder::new(file)?;
            let (width, height) = decoder.dimensions();
            if u64::from(width) * u64::from(height) > JXL_MAX_PIXELS {
                return Err(Error::TooLarge);
            }
            decoder.set_limits(limits(JXL_MAX_ALLOC))?;
            (Box::new(decoder), Orientation::NoTransforms)
        } else {
            let mut reader = ImageReader::new(file);
            if let Ok(format) = ImageFormat::from_path(path) {
                reader.set_format(format);
            }
            let mut reader = reader.with_guessed_format()?;
            reader.limits(limits(MAX_ALLOC));
            let mut decoder = reader.into_decoder()?;
            let orientation = decoder.orientation()?;
            (Box::new(decoder), orientation)
        };
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    let (width, height) = (image.width(), image.height());
    if width > max_side || height > max_side {
        image = image.thumbnail(max_side, max_side);
    }
    Ok(Picture {
        image: image.into_rgba8(),
        width,
        height,
    })
}

#[cfg(test)]
mod tests;
