use image::{ImageEncoder, Rgb, RgbImage};

use super::*;

fn png(width: u32, height: u32) -> Vec<u8> {
    let mut png = Vec::new();
    image::codecs::png::PngEncoder::new(&mut png)
        .write_image(
            RgbImage::from_pixel(width, height, Rgb([200, 30, 30])).as_raw(),
            width,
            height,
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    png
}

fn png_header(width: u32, height: u32) -> Vec<u8> {
    let mut data = png(1, 1);
    data[16..20].copy_from_slice(&width.to_be_bytes());
    data[20..24].copy_from_slice(&height.to_be_bytes());
    let mut crc = flate2::Crc::new();
    crc.update(&data[12..29]);
    data[29..33].copy_from_slice(&crc.sum().to_be_bytes());
    data
}

#[test]
fn embedded_images_are_allowed_only_within_the_side_and_memory_limits() {
    for (width, height, want) in [
        (1, 1, true),
        (16_384, 8_192, true),
        (16_385, 1, false),
        (1, 16_385, false),
        (16_384, 8_193, false),
    ] {
        assert_eq!(allowed(width, height), want, "{width}x{height}");
    }
    for (what, data, want) in [
        ("a small png", png(4, 2), true),
        ("a large png header", png_header(16_384, 8_192), true),
        ("an oversized png header", png_header(16_385, 1), false),
        ("data that isn't an image", b"not an image".to_vec(), false),
    ] {
        assert_eq!(fits(&data), want, "{what}");
    }
}

fn with_fonts(families: &[&str]) -> fontdb::Database {
    let bundled = egui::FontDefinitions::default().font_data;
    let mut fonts = fontdb::Database::new();
    for family in families {
        let name = if *family == "Ubuntu" {
            "Ubuntu-Light"
        } else {
            family
        };
        fonts.load_font_data((*bundled[name].font).as_ref().to_vec());
    }
    fonts
}

#[test]
fn the_first_installed_family_wanted_is_used_or_else_any_installed_one() {
    let hack = Some("Hack".to_owned());
    for (installed_families, wanted, want) in [
        (&[][..], &MONO[..], None),
        (&["Hack"], &MONO, hack.clone()),
        (&["Hack"], &SANS, hack.clone()),
        (&["Ubuntu", "Hack"], &["Nope", "Hack", "Ubuntu"], hack),
        (
            &["Hack", "Ubuntu"],
            &["Ubuntu", "Hack"],
            Some("Ubuntu".to_owned()),
        ),
    ] {
        assert_eq!(
            installed(&with_fonts(installed_families), wanted),
            want,
            "{wanted:?} with {installed_families:?}"
        );
    }
}
