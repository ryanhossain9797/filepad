use std::fs;
use std::io::Write;

use image::codecs::jpeg::JpegEncoder;
use image::{ImageEncoder, Rgb, RgbImage};

use super::*;

fn png(path: &Path, width: u32, height: u32) {
    RgbImage::from_pixel(width, height, Rgb([200, 30, 30]))
        .save(path)
        .unwrap();
}

#[test]
fn only_the_formats_it_decodes_are_viewable() {
    for name in [
        "a.png", "b.JPG", "c.jpeg", "d.gif", "e.webp", "f.bmp", "g.tiff", "h.ico",
    ] {
        assert!(viewable(Path::new(name)), "{name}");
    }
    for name in ["a.heic", "b.avif", "c.svg", "d.jxl", "png", "e.txt"] {
        assert!(!viewable(Path::new(name)), "{name}");
    }
}

#[test]
fn a_large_image_is_scaled_down_but_reports_its_real_size() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("wide.png");
    png(&path, 400, 100);
    let picture = decode(&path, 128).unwrap();
    assert_eq!((picture.width, picture.height), (400, 100));
    assert_eq!(picture.image.dimensions(), (128, 32));
    let full = decode(&path, 4096).unwrap();
    assert_eq!(full.image.dimensions(), (400, 100));
}

#[test]
fn exif_orientation_is_applied() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("phone.jpg");
    let exif = [
        b'M', b'M', 0, 42, 0, 0, 0, 8, 0, 1, 0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, 6, 0, 0, 0, 0, 0, 0,
    ];
    let pixels = RgbImage::from_pixel(40, 20, Rgb([10, 200, 10]));
    let mut file = fs::File::create(&path).unwrap();
    let mut encoder = JpegEncoder::new(&mut file);
    encoder.set_exif_metadata(exif.to_vec()).unwrap();
    encoder
        .write_image(pixels.as_raw(), 40, 20, image::ExtendedColorType::Rgb8)
        .unwrap();
    drop(file);
    let picture = decode(&path, 4096).unwrap();
    assert_eq!((picture.width, picture.height), (20, 40));
    assert_eq!(picture.image.dimensions(), (20, 40));
}

#[test]
fn an_oversized_header_is_refused_before_decoding() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("bomb.png");
    let mut file = fs::File::create(&path).unwrap();
    file.write_all(b"\x89PNG\r\n\x1a\n").unwrap();
    let mut ihdr = b"IHDR".to_vec();
    ihdr.extend_from_slice(&40_000u32.to_be_bytes());
    ihdr.extend_from_slice(&40_000u32.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    file.write_all(&13u32.to_be_bytes()).unwrap();
    file.write_all(&ihdr).unwrap();
    file.write_all(&crc32(&ihdr).to_be_bytes()).unwrap();
    drop(file);
    let err = decode(&path, 4096).err().unwrap();
    assert!(matches!(err, Error::TooLarge), "{err:?}");
    assert_eq!(err.to_string(), "it's too large to view");
}

#[test]
fn a_file_that_isnt_an_image_says_so() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("broken.jpg");
    fs::write(&path, "not a picture").unwrap();
    let err = decode(&path, 4096).err().unwrap();
    assert!(
        err.to_string().starts_with("it isn't a readable image"),
        "{err}"
    );
}

fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in bytes {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

#[test]
fn a_pipe_is_refused_without_opening_it() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("pipe.png");
    let made = std::process::Command::new("mkfifo")
        .arg(&path)
        .status()
        .unwrap();
    assert!(made.success());
    let (send, decoded) = std::sync::mpsc::channel();
    std::thread::spawn(move || send.send(decode(&path, 4096).err()));
    let err = decoded
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("decoding a pipe blocked")
        .unwrap();
    assert!(matches!(err, Error::NotAFile), "{err:?}");
}
