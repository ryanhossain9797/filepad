use std::time::Duration;

use image::{Rgb, RgbImage};
use rstest::rstest;

use super::*;

#[test]
fn the_uri_hashes_like_the_spec() {
    assert_eq!(
        file_for(Path::new("/c"), "file:///home/jens/photos/me.png"),
        Path::new("/c/normal/c6ee772d9e49320e97ec29a7eb5b1697.png")
    );
}

fn picture(path: &Path, color: [u8; 3]) {
    RgbImage::from_pixel(300, 150, Rgb(color))
        .save(path)
        .unwrap();
}

#[test]
fn a_thumbnail_is_cached_with_its_uri_and_time_and_redone_when_the_file_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let (cache, path) = (tmp.path().join("thumbnails"), tmp.path().join("photo.png"));
    picture(&path, [250, 0, 0]);
    let made = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let first = load_or_make(&path, made, Some(&cache), Source::Picture).unwrap();
    assert_eq!(first.dimensions(), (128, 64));
    let file = file_for(&cache, &uri::encode(&path));
    let reader = png::Decoder::new(BufReader::new(File::open(&file).unwrap()))
        .read_info()
        .unwrap();
    let text = &reader.info().uncompressed_latin1_text;
    let value = |key: &str| {
        text.iter()
            .find(|t| t.keyword == key)
            .map(|t| t.text.clone())
    };
    assert_eq!(value("Thumb::URI"), Some(uri::encode(&path)));
    assert_eq!(value("Thumb::MTime").as_deref(), Some("1700000000"));

    picture(&path, [0, 0, 250]);
    let cached = load_or_make(&path, made, Some(&cache), Source::Picture).unwrap();
    assert_eq!(cached.get_pixel(10, 10).0[..3], [250, 0, 0]);
    let later = made + Duration::from_secs(5);
    let redone = load_or_make(&path, later, Some(&cache), Source::Picture).unwrap();
    assert_eq!(redone.get_pixel(10, 10).0[..3], [0, 0, 250]);
}

#[test]
fn images_inside_the_cache_and_unreadable_files_get_no_thumbnail_file() {
    let tmp = tempfile::tempdir().unwrap();
    let cache = tmp.path().join("thumbnails");
    fs::create_dir_all(cache.join("normal")).unwrap();
    let inside = cache.join("normal/other.png");
    picture(&inside, [1, 2, 3]);
    load_or_make(&inside, UNIX_EPOCH, Some(&cache), Source::Picture).unwrap();
    assert!(!file_for(&cache, &uri::encode(&inside)).exists());

    let broken = tmp.path().join("broken.png");
    fs::write(&broken, "nope").unwrap();
    assert!(load_or_make(&broken, UNIX_EPOCH, Some(&cache), Source::Picture).is_err());
    assert!(!file_for(&cache, &uri::encode(&broken)).exists());
}

#[rstest]
#[case::bigger_than_the_tier(512, 512)]
#[case::past_the_image_limits(16_385, 1)]
fn a_cached_thumbnail_too_big_for_its_tier_is_made_again(#[case] width: u32, #[case] height: u32) {
    let tmp = tempfile::tempdir().unwrap();
    let (cache, path) = (tmp.path().join("thumbnails"), tmp.path().join("photo.png"));
    picture(&path, [250, 0, 0]);
    let made = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let (uri, file) = (uri::encode(&path), file_for(&cache, &uri::encode(&path)));
    let planted = RgbaImage::from_pixel(width, height, image::Rgba([0, 0, 250, 255]));
    save(&file, &planted, &uri, "1700000000").unwrap();

    let thumbnail = load_or_make(&path, made, Some(&cache), Source::Picture).unwrap();
    assert_eq!(thumbnail.dimensions(), (128, 64));
    assert_eq!(thumbnail.get_pixel(10, 10).0[..3], [250, 0, 0]);
    let again = load_or_make(&path, made, Some(&cache), Source::Picture).unwrap();
    assert_eq!(again.dimensions(), (128, 64));
    assert_eq!(
        image::image_dimensions(&file).unwrap(),
        (128, 64),
        "the planted entry is replaced"
    );
}

#[rstest]
#[case::the_tier(128, 128)]
#[case::smaller(40, 20)]
fn a_cached_thumbnail_within_its_tier_is_used_as_it_is(#[case] width: u32, #[case] height: u32) {
    let tmp = tempfile::tempdir().unwrap();
    let (cache, path) = (tmp.path().join("thumbnails"), tmp.path().join("photo.png"));
    picture(&path, [250, 0, 0]);
    let made = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
    let (uri, file) = (uri::encode(&path), file_for(&cache, &uri::encode(&path)));
    let planted = RgbaImage::from_pixel(width, height, image::Rgba([0, 0, 250, 255]));
    save(&file, &planted, &uri, "1700000000").unwrap();

    let thumbnail = load_or_make(&path, made, Some(&cache), Source::Picture).unwrap();
    assert_eq!(thumbnail.dimensions(), (width, height));
    assert_eq!(thumbnail.get_pixel(0, 0).0, [0, 0, 250, 255]);
}
