use egui::{Color32, ColorImage};

use super::{save, vivid};

fn half_red() -> ColorImage {
    let mut image = ColorImage::new([2, 2], vec![Color32::from_gray(128); 4]);
    image.pixels[0] = Color32::RED;
    image.pixels[3] = Color32::BLUE;
    image
}

#[test]
fn vivid_counts_strongly_coloured_pixels() {
    assert!((vivid(&half_red()) - 0.5).abs() < 1e-9);
}

#[test]
fn the_extension_picks_png_or_ppm() {
    let tmp = tempfile::tempdir().unwrap();
    let png = tmp.path().join("shot.png");
    save(&png, &half_red()).unwrap();
    let decoded = image::open(&png).unwrap().into_rgb8();
    assert_eq!(decoded.dimensions(), (2, 2));
    assert_eq!(decoded.get_pixel(0, 0).0, [255, 0, 0]);
    let ppm = tmp.path().join("shot.ppm");
    save(&ppm, &half_red()).unwrap();
    let bytes = std::fs::read(&ppm).unwrap();
    assert!(bytes.starts_with(b"P6\n2 2\n255\n"));
    assert_eq!(bytes.len(), 11 + 12);
}
