use std::path::Path;

use super::FileType;

fn of(name: &str) -> FileType {
    FileType::of(Path::new(name), false)
}

#[test]
fn extensions_pick_the_type() {
    assert_eq!(of("notes.txt"), FileType::Text);
    assert_eq!(of("main.rs"), FileType::Code);
    assert_eq!(of("book.pdf"), FileType::Document);
    assert_eq!(of("photo.jpg"), FileType::Image);
    assert_eq!(of("clip.mkv"), FileType::Video);
    assert_eq!(of("song.flac"), FileType::Audio);
    assert_eq!(of("backup.zip"), FileType::Archive);
    assert_eq!(of("Filepad-x86_64.AppImage"), FileType::Executable);
}

#[test]
fn case_doesnt_matter() {
    assert_eq!(of("PHOTO.JPG"), FileType::Image);
    assert_eq!(of("Song.Mp3"), FileType::Audio);
}

#[test]
fn compound_suffixes_use_the_last_one() {
    assert_eq!(of("photos.tar.gz"), FileType::Archive);
    assert_eq!(of("notes.txt.bak"), FileType::Other);
}

#[test]
fn unknown_or_missing_extensions_are_other() {
    assert_eq!(of("README"), FileType::Other);
    assert_eq!(of("data.xyz"), FileType::Other);
    assert_eq!(of(".bashrc"), FileType::Other);
}

#[test]
fn the_execute_bit_only_matters_without_a_known_extension() {
    assert_eq!(FileType::of(Path::new("game"), true), FileType::Executable);
    assert_eq!(FileType::of(Path::new("build.sh"), true), FileType::Code);
    assert_eq!(FileType::of(Path::new("photo.png"), true), FileType::Image);
}

#[test]
fn files_on_a_drive_that_marks_everything_executable_keep_their_type() {
    assert_eq!(
        FileType::of(Path::new("Movie.en.srt"), true),
        FileType::Text
    );
    assert_eq!(FileType::of(Path::new("Movie.ass"), true), FileType::Text);
    assert_eq!(FileType::of(Path::new("save.dat"), true), FileType::Other);
}
