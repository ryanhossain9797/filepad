use std::fs;
use std::io::Write;
use std::path::PathBuf;

use image::codecs::jpeg::JpegEncoder;
use image::{ImageEncoder, Rgb, RgbImage};
use rstest::rstest;

use super::*;

fn png(path: &Path, width: u32, height: u32) {
    RgbImage::from_pixel(width, height, Rgb([200, 30, 30]))
        .save(path)
        .unwrap();
}

#[rstest]
#[case("a.png", true)]
#[case("b.JPG", true)]
#[case("c.jpeg", true)]
#[case("d.gif", true)]
#[case("e.webp", true)]
#[case("f.bmp", true)]
#[case("g.tiff", true)]
#[case("h.ico", true)]
#[case("i.svg", true)]
#[case("j.SVGZ", true)]
#[case("k.jxl", true)]
#[case("a.heic", false)]
#[case("b.avif", false)]
#[case("png", false)]
#[case("svg", false)]
#[case("e.txt", false)]
fn only_the_formats_it_decodes_are_viewable(#[case] name: &str, #[case] want: bool) {
    assert_eq!(viewable(Path::new(name)), want, "{name}");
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

fn fixture(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data")
        .join(name)
}

fn halves(picture: &Picture) {
    let image = &picture.image;
    let (width, height) = image.dimensions();
    let left = image.get_pixel(width / 4, height / 2).0;
    let right = image.get_pixel(width * 3 / 4, height / 2).0;
    assert!(left[0] > 200 && left[2] < 50, "{left:?}");
    assert!(right[2] > 200 && right[0] < 50, "{right:?}");
}

#[test]
fn jpeg_xl_is_decoded_and_recognised_by_its_contents() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("named.png");
    fs::copy(fixture("halves.jxl"), &path).unwrap();
    let picture = decode(&path, 4096).unwrap();
    assert_eq!((picture.width, picture.height), (40, 20));
    assert_eq!(picture.image.dimensions(), (40, 20));
    halves(&picture);
}

const HALVES_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20">
<rect width="20" height="20" fill="red"/><rect x="20" width="20" height="20" fill="blue"/>
</svg>"#;

#[test]
fn an_svg_is_drawn_large_enough_to_view_but_reports_its_own_size() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("halves.svg");
    fs::write(&path, HALVES_SVG).unwrap();
    let picture = decode(&path, 16_384).unwrap();
    assert_eq!((picture.width, picture.height), (40, 20));
    assert_eq!(picture.image.dimensions(), (2048, 1024));
    halves(&picture);
    let small = decode(&path, 128).unwrap();
    assert_eq!(small.image.dimensions(), (128, 64));
    halves(&small);
}

#[test]
fn a_compressed_svg_is_drawn() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("halves.svgz");
    let mut gz = flate2::write::GzEncoder::new(
        fs::File::create(&path).unwrap(),
        flate2::Compression::default(),
    );
    gz.write_all(HALVES_SVG.as_bytes()).unwrap();
    gz.finish().unwrap();
    halves(&decode(&path, 128).unwrap());
}

#[test]
fn a_compressed_svg_that_inflates_too_far_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("bomb.svgz");
    let mut gz = flate2::write::GzEncoder::new(
        fs::File::create(&path).unwrap(),
        flate2::Compression::fast(),
    );
    let zeros = vec![b' '; 1 << 20];
    for _ in 0..65 {
        gz.write_all(&zeros).unwrap();
    }
    gz.finish().unwrap();
    let err = decode(&path, 128).err().unwrap();
    assert!(matches!(err, Error::TooLarge), "{err:?}");
}

#[test]
fn an_svg_never_opens_files_it_names() {
    let tmp = tempfile::tempdir().unwrap();
    let pipe = tmp.path().join("pipe.png");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap();
    assert!(made.success());
    let path = tmp.path().join("linked.svg");
    fs::write(
        &path,
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"><image href="{}" width="10" height="10"/></svg>"#,
            pipe.display()
        ),
    )
    .unwrap();
    let (send, decoded) = std::sync::mpsc::channel();
    std::thread::spawn(move || send.send(decode(&path, 128).is_ok()));
    let drawn = decoded
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("drawing the SVG opened the file it names");
    assert!(drawn);
}

#[test]
fn a_broken_svg_says_its_unreadable() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("broken.svg");
    fs::write(&path, "<svg").unwrap();
    let err = decode(&path, 128).err().unwrap();
    assert!(
        err.to_string().starts_with("it isn't a readable image"),
        "{err}"
    );
}

#[test]
fn a_camera_sized_jpeg_xl_fits_its_memory_limit() {
    let picture = decode(&fixture("24mp.jxl"), 1024).unwrap();
    assert_eq!((picture.width, picture.height), (6000, 4000));
}

#[test]
fn a_jpeg_xl_beyond_fifty_megapixels_is_too_large() {
    let err = decode(&fixture("too-large.jxl"), 1024).err().unwrap();
    assert!(matches!(err, Error::TooLarge), "{err:?}");
}

#[test]
fn svg_text_is_drawn_with_an_installed_font() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("text.svg");
    fs::write(
        &path,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="200" height="50"><text x="5" y="40" font-size="40">Hello</text></svg>"#,
    )
    .unwrap();
    let picture = decode(&path, 128).unwrap();
    let ink = picture.image.pixels().filter(|p| p.0[3] > 128).count();
    assert!(ink > 100, "{ink}");
}

fn base64(bytes: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (i, &b)| n | u32::from(b) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(TABLE[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn svg_with_embedded_png(dir: &Path, width: u32, height: u32) -> PathBuf {
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            RgbImage::from_pixel(width, height, Rgb([200, 30, 30])).as_raw(),
            width,
            height,
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    let path = dir.join("embedded.svg");
    fs::write(
        &path,
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="64" height="64"><image width="64" height="64" preserveAspectRatio="none" href="data:image/png;base64,{}"/></svg>"#,
            base64(&png)
        ),
    )
    .unwrap();
    path
}

fn ink(picture: &Picture) -> usize {
    picture.image.pixels().filter(|p| p.0[3] > 128).count()
}

#[test]
fn an_image_embedded_in_an_svg_is_drawn() {
    let tmp = tempfile::tempdir().unwrap();
    let picture = decode(&svg_with_embedded_png(tmp.path(), 16, 1), 128).unwrap();
    assert!(ink(&picture) > 1000, "{}", ink(&picture));
}

#[test]
fn an_image_embedded_in_an_svg_beyond_the_size_limit_is_left_out() {
    let tmp = tempfile::tempdir().unwrap();
    let picture = decode(&svg_with_embedded_png(tmp.path(), 16_385, 1), 128).unwrap();
    assert_eq!(ink(&picture), 0);
}

#[test]
fn images_are_decoded_by_their_contents_whatever_the_name() {
    let tmp = tempfile::tempdir().unwrap();
    let drawing = tmp.path().join("drawing");
    fs::write(&drawing, HALVES_SVG).unwrap();
    assert_eq!(decode(&drawing, 128).unwrap().image.dimensions(), (128, 64));
    let photo = tmp.path().join("photo.svg");
    png(&tmp.path().join("photo.png"), 30, 10);
    fs::rename(tmp.path().join("photo.png"), &photo).unwrap();
    assert_eq!(decode(&photo, 128).unwrap().width, 30);
}
