use super::*;

#[test]
fn an_embedded_image_within_the_limits_is_allowed() {
    assert!(allowed(1, 1));
    assert!(allowed(16_384, 8_192));
}

#[test]
fn an_embedded_image_beyond_the_limits_is_not() {
    assert!(!allowed(16_385, 1));
    assert!(!allowed(1, 16_385));
    assert!(!allowed(16_384, 8_193));
}

#[test]
fn data_that_isnt_an_image_doesnt_fit() {
    assert!(!fits(b"not an image"));
}

#[test]
fn the_png_icon_is_the_svg_icon_drawn_at_256_pixels() {
    let packaging = Path::new(env!("CARGO_MANIFEST_DIR")).join("packaging");
    let svg = std::fs::read(packaging.join("filepad.svg")).unwrap();
    let tree = usvg::Tree::from_data(&svg, &usvg::Options::default()).unwrap();
    let mut pixmap = resvg::tiny_skia::Pixmap::new(256, 256).unwrap();
    let scale = 256.0 / tree.size().width();
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale, scale),
        &mut pixmap.as_mut(),
    );
    let drawn = image::load_from_memory(&pixmap.encode_png().unwrap())
        .unwrap()
        .to_rgba8();
    let shipped = image::open(packaging.join("filepad.png"))
        .unwrap()
        .to_rgba8();
    assert_eq!(drawn.dimensions(), shipped.dimensions());
    let different = drawn
        .pixels()
        .zip(shipped.pixels())
        .filter(|(a, b)| a.0.iter().zip(b.0).any(|(&x, y)| x.abs_diff(y) > 64))
        .count();
    assert!(
        different * 200 < drawn.pixels().len(),
        "packaging/filepad.png is out of date ({different} pixels differ): resvg -w 256 -h 256 packaging/filepad.svg packaging/filepad.png"
    );
}
