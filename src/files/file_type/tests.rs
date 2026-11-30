use std::path::Path;

use rstest::rstest;

use super::FileType;
use super::FileType::{Archive, Audio, Code, Document, Executable, Image, Other, Text, Video};

#[rstest]
#[case("notes.txt", false, Text)]
#[case("main.rs", false, Code)]
#[case("book.pdf", false, Document)]
#[case("photo.jpg", false, Image)]
#[case("clip.mp4", false, Video)]
#[case("clip.mkv", false, Video)]
#[case("song.flac", false, Audio)]
#[case("song.m4a", false, Audio)]
#[case("song.wav", false, Audio)]
#[case("backup.zip", false, Archive)]
#[case("Filepad-x86_64.AppImage", false, Executable)]
#[case("PHOTO.JPG", false, Image)]
#[case("SONG.MP3", false, Audio)]
#[case("Song.Mp3", false, Audio)]
#[case("photos.tar.gz", false, Archive)]
#[case("notes.txt.bak", false, Other)]
#[case("README", false, Other)]
#[case("data.xyz", false, Other)]
#[case(".bashrc", false, Other)]
#[case("game", true, Executable)]
#[case("build.sh", true, Code)]
#[case("photo.png", true, Image)]
#[case("Movie.en.srt", true, Text)]
#[case("Movie.ass", true, Text)]
#[case("save.dat", true, Other)]
fn the_last_extension_picks_the_type_and_the_execute_bit_only_fills_in(
    #[case] name: &str,
    #[case] executable: bool,
    #[case] want: FileType,
) {
    assert_eq!(
        FileType::of(Path::new(name), executable),
        want,
        "{name} (executable: {executable})"
    );
}
