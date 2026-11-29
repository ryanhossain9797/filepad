use std::path::Path;

use super::FileType;

#[test]
fn the_last_extension_picks_the_type_and_the_execute_bit_only_fills_in() {
    for (name, executable, want) in [
        ("notes.txt", false, FileType::Text),
        ("main.rs", false, FileType::Code),
        ("book.pdf", false, FileType::Document),
        ("photo.jpg", false, FileType::Image),
        ("clip.mp4", false, FileType::Video),
        ("clip.mkv", false, FileType::Video),
        ("song.flac", false, FileType::Audio),
        ("song.m4a", false, FileType::Audio),
        ("song.wav", false, FileType::Audio),
        ("backup.zip", false, FileType::Archive),
        ("Filepad-x86_64.AppImage", false, FileType::Executable),
        ("PHOTO.JPG", false, FileType::Image),
        ("SONG.MP3", false, FileType::Audio),
        ("Song.Mp3", false, FileType::Audio),
        ("photos.tar.gz", false, FileType::Archive),
        ("notes.txt.bak", false, FileType::Other),
        ("README", false, FileType::Other),
        ("data.xyz", false, FileType::Other),
        (".bashrc", false, FileType::Other),
        ("game", true, FileType::Executable),
        ("build.sh", true, FileType::Code),
        ("photo.png", true, FileType::Image),
        ("Movie.en.srt", true, FileType::Text),
        ("Movie.ass", true, FileType::Text),
        ("save.dat", true, FileType::Other),
    ] {
        assert_eq!(
            FileType::of(Path::new(name), executable),
            want,
            "{name} (executable: {executable})"
        );
    }
}
