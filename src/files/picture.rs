use std::io;
use std::path::Path;

use image::{DynamicImage, ImageDecoder, ImageReader, Limits, RgbaImage};

const EXTENSIONS: [&str; 9] = [
    "png", "jpg", "jpeg", "gif", "webp", "bmp", "tif", "tiff", "ico",
];
const MAX_SIDE: u32 = 16_384;
const MAX_ALLOC: u64 = 512 << 20;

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

pub fn viewable(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| EXTENSIONS.iter().any(|e| ext.eq_ignore_ascii_case(e)))
}

pub fn decode(path: &Path, max_side: u32) -> Result<Picture, Error> {
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_SIDE);
    limits.max_image_height = Some(MAX_SIDE);
    limits.max_alloc = Some(MAX_ALLOC);
    if !std::fs::metadata(path)?.is_file() {
        return Err(Error::NotAFile);
    }
    let mut reader = ImageReader::open(path)?.with_guessed_format()?;
    reader.limits(limits);
    let mut decoder = reader.into_decoder()?;
    let orientation = decoder.orientation()?;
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
