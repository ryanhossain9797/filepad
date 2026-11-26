use std::fs::File;
use std::io::{BufRead, BufReader, ErrorKind, Read};
use std::path::Path;
use std::sync::{Arc, OnceLock};

use flate2::bufread::MultiGzDecoder;
use image::RgbaImage;
use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{self, fontdb};

use super::{Error, Picture};

const MAX_BYTES: u64 = 64 << 20;
const RASTER_SIDE: f32 = 2048.0;
const MAX_RASTER_SIDE: u32 = 4096;
const GZIP: &[u8] = &[0x1F, 0x8B];

fn fonts() -> Arc<fontdb::Database> {
    static FONTS: OnceLock<Arc<fontdb::Database>> = OnceLock::new();
    Arc::clone(FONTS.get_or_init(|| {
        let mut fonts = fontdb::Database::new();
        fonts.load_system_fonts();
        Arc::new(fonts)
    }))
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
    let mut options = usvg::Options {
        fontdb: fonts(),
        ..usvg::Options::default()
    };
    options.image_href_resolver.resolve_string = Box::new(|_, _| None);
    let tree =
        usvg::Tree::from_data(&data, &options).map_err(|err| Error::Unreadable(err.to_string()))?;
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
