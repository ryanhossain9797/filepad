use std::ffi::CString;
use std::path::Path;
use std::time::{Duration, Instant};

use image::{DynamicImage, RgbaImage};
use rsmpv::{Event, Node};

pub const CONTAINED: [(&str, &str); 2] =
    [("access-references", "no"), ("load-unsafe-playlists", "no")];
const OPTIONS: [(&str, &str); 11] = [
    ("vo", "null"),
    ("ao", "null"),
    ("aid", "no"),
    ("sid", "no"),
    ("pause", "yes"),
    ("hwdec", "no"),
    ("hr-seek", "no"),
    ("start", "20%"),
    ("config", "no"),
    ("terminal", "no"),
    ("input-default-bindings", "no"),
];
const TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("libmpv couldn't {0}: {1}")]
    Mpv(&'static str, rsmpv::Error),
    #[error("it has no picture")]
    NoPicture,
    #[error("it took too long")]
    TimedOut,
    #[error("it isn't a regular file")]
    NotAFile,
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

pub fn load_file(core: &rsmpv::Handle, path: &Path) -> Result<(), rsmpv::Error> {
    let path = CString::new(path.as_os_str().as_encoded_bytes())
        .map_err(|_| rsmpv::Error::InvalidParameter)?;
    let mut args = [c"loadfile".as_ptr(), path.as_ptr(), std::ptr::null()];
    // SAFETY: rsmpv owns the live handle; the NUL-terminated strings and argument array outlive the call. The sys escape hatch preserves non-UTF-8 filenames, which the wrapper's str commands cannot represent. ~keep
    let code = unsafe { rsmpv::sys::mpv_command(core.as_raw(), args.as_mut_ptr()) };
    if code < 0 {
        return Err(rsmpv::Error::from_raw(code));
    }
    Ok(())
}

pub fn grab(path: &Path, max_side: u32) -> Result<RgbaImage, Error> {
    if !std::fs::metadata(path)?.is_file() {
        return Err(Error::NotAFile);
    }
    let builder = rsmpv::Mpv::builder().map_err(|err| Error::Mpv("start", err))?;
    let options: &rsmpv::Handle = &builder;
    for (name, value) in CONTAINED.into_iter().chain(OPTIONS) {
        options
            .set_property(name, value)
            .map_err(|err| Error::Mpv("set its options", err))?;
    }
    let mut core = builder.build().map_err(|err| Error::Mpv("start", err))?;
    load_file(&core, path).map_err(|err| Error::Mpv("open the file", err))?;
    let deadline = Instant::now() + TIMEOUT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(Error::TimedOut);
        }
        match core.wait_event(left.as_secs_f64()) {
            Some(Event::PlaybackRestart) => break,
            Some(Event::EndFile { .. } | Event::Shutdown) => return Err(Error::NoPicture),
            _ => {}
        }
    }
    let shot = core
        .command_ret(&["screenshot-raw", "video"])
        .map_err(|_| Error::NoPicture)?;
    let image = rgba(&shot).ok_or(Error::NoPicture)?;
    let (width, height) = image.dimensions();
    if width > max_side || height > max_side {
        return Ok(DynamicImage::ImageRgba8(image)
            .thumbnail(max_side, max_side)
            .into_rgba8());
    }
    Ok(image)
}

fn rgba(shot: &Node) -> Option<RgbaImage> {
    let Node::Map(fields) = shot else {
        return None;
    };
    let field = |name: &str| fields.iter().find(|(key, _)| key == name).map(|(_, v)| v);
    let number = |name: &str| match field(name) {
        Some(Node::Int64(n)) => usize::try_from(*n).ok(),
        _ => None,
    };
    let (width, height, stride) = (number("w")?, number("h")?, number("stride")?);
    let (Some(Node::String(format)), Some(Node::ByteArray(data))) =
        (field("format"), field("data"))
    else {
        return None;
    };
    if format != "bgr0" || width == 0 || stride < width * 4 || data.len() < stride * height {
        return None;
    }
    let mut pixels = Vec::with_capacity(width * height * 4);
    for row in data.chunks_exact(stride).take(height) {
        for bgr in row[..width * 4].as_chunks::<4>().0 {
            pixels.extend_from_slice(&[bgr[2], bgr[1], bgr[0], 255]);
        }
    }
    RgbaImage::from_raw(
        u32::try_from(width).ok()?,
        u32::try_from(height).ok()?,
        pixels,
    )
}

#[cfg(test)]
pub mod outside;
#[cfg(test)]
mod tests;
