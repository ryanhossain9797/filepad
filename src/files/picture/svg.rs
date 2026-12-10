use std::fs::File;
use std::io::{BufRead, BufReader, Cursor, ErrorKind, Read};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use flate2::bufread::MultiGzDecoder;
use image::{ImageReader, RgbaImage};
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{self, fontdb};

use super::{Error, MAX_ALLOC, MAX_SIDE, Picture};

const MAX_BYTES: u64 = 64 << 20;
const RASTER_SIDE: f32 = 2048.0;
const MAX_RASTER_SIDE: u32 = 4096;
const GZIP: &[u8] = &[0x1F, 0x8B];

const SERIF: [&str; 4] = [
    "DejaVu Serif",
    "Noto Serif",
    "Liberation Serif",
    "Times New Roman",
];
const SANS: [&str; 5] = [
    "DejaVu Sans",
    "Noto Sans",
    "Liberation Sans",
    "Cantarell",
    "Arial",
];
const MONO: [&str; 4] = [
    "DejaVu Sans Mono",
    "Noto Sans Mono",
    "Liberation Mono",
    "Hack",
];

fn installed(fonts: &fontdb::Database, wanted: &[&str]) -> Option<String> {
    let has = |name: &str| {
        fonts
            .faces()
            .any(|face| face.families.iter().any(|(family, _)| family == name))
    };
    wanted
        .iter()
        .find(|name| has(name))
        .map(|name| (*name).to_owned())
        .or_else(|| {
            fonts
                .faces()
                .find_map(|face| face.families.first())
                .map(|(family, _)| family.clone())
        })
}

fn fonts() -> &'static usvg::FontdbResolver {
    static FONTS: OnceLock<usvg::FontdbResolver> = OnceLock::new();
    FONTS.get_or_init(|| usvg::FontdbResolver::new(database))
}

fn database() -> fontdb::Database {
    let mut fonts = fontdb::Database::new();
    fonts.load_system_fonts();
    if let Some(serif) = installed(&fonts, &SERIF) {
        fonts.set_serif_family(serif);
    }
    if let Some(sans) = installed(&fonts, &SANS) {
        fonts.set_sans_serif_family(sans.clone());
        fonts.set_cursive_family(sans.clone());
        fonts.set_fantasy_family(sans);
    }
    if let Some(mono) = installed(&fonts, &MONO) {
        fonts.set_monospace_family(mono);
    }
    fonts
}

fn allowed(width: u32, height: u32) -> bool {
    width <= MAX_SIDE && height <= MAX_SIDE && u64::from(width) * u64::from(height) * 4 <= MAX_ALLOC
}

fn fits(data: &[u8]) -> bool {
    ImageReader::new(Cursor::new(data))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok())
        .is_some_and(|(width, height)| allowed(width, height))
}

fn embedded() -> usvg::ImageHrefDataResolverFn<'static> {
    let default = usvg::ImageHrefResolver::default_data_resolver();
    Box::new(move |mime, data, options, resolvers| {
        let image = default(mime, Arc::clone(&data), options, resolvers)?;
        (matches!(image, usvg::ImageKind::SVG(_)) || fits(&data)).then_some(image)
    })
}

fn read(path: &Path) -> Result<Vec<u8>, Error> {
    let mut file = BufReader::new(File::open(path)?);
    let source: Box<dyn Read> = if file.fill_buf()?.starts_with(GZIP) {
        Box::new(MultiGzDecoder::new(file))
    } else {
        Box::new(file)
    };
    let mut data = Vec::new();
    source
        .take(MAX_BYTES + 1)
        .read_to_end(&mut data)
        .map_err(|err| match err.kind() {
            ErrorKind::InvalidData | ErrorKind::InvalidInput | ErrorKind::UnexpectedEof => {
                Error::Unreadable(err.to_string())
            }
            _ => err.into(),
        })?;
    if data.len() as u64 > MAX_BYTES {
        return Err(Error::TooLarge);
    }
    Ok(data)
}

pub(super) fn render(path: &Path, max_side: u32) -> Result<Picture, Error> {
    let data = read(path)?;
    let resolvers = usvg::Resolvers {
        image_href: usvg::ImageHrefResolver {
            resolve_data: embedded(),
            resolve_string: Box::new(|_, _, _| None),
        },
        font: fonts(),
    };
    let tree = usvg::Tree::from_data(&data, &usvg::Options::default(), &resolvers)
        .map_err(|err| Error::Unreadable(err.to_string()))?;
    let size = tree.size();
    let long = size.width().max(size.height());
    let side = long
        .max(RASTER_SIDE)
        .min(max_side.min(MAX_RASTER_SIDE) as f32);
    let scale = side / long;
    let pixels = |length: f32| ((length * scale).round() as u32).max(1);
    let (width, height) = (pixels(size.width()), pixels(size.height()));
    let mut pixmap = Pixmap::new(width, height).ok_or(Error::TooLarge)?;
    resvg::render(
        &tree,
        Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let rgba = pixmap
        .pixels()
        .iter()
        .flat_map(|pixel| {
            let color = pixel.demultiply();
            [color.red(), color.green(), color.blue(), color.alpha()]
        })
        .collect();
    let image = RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| Error::Unreadable("the rendered size didn't match".to_owned()))?;
    Ok(Picture {
        image,
        width: size.width().ceil() as u32,
        height: size.height().ceil() as u32,
    })
}

#[cfg(test)]
mod tests;
