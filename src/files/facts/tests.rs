use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use rstest::rstest;

use super::Facts;
use crate::files::archive;
use crate::files::entries::load_dir;

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
const MP4: &[u8] = b"\0\0\0\x18ftypmp42\0\0\0\0";
const ELF: &[u8] = b"\x7fELF\x02\x01\x01\0";

fn facts(dir: &Path, name: &str) -> Facts {
    let entries = load_dir(dir).unwrap();
    let entry = entries.iter().find(|e| e.name == name).unwrap();
    Facts::of(entry)
}

fn write(dir: &Path, name: &str, contents: &[u8], mode: u32) {
    let path = dir.join(name);
    fs::write(&path, contents).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
}

fn tar_gz(path: &Path) {
    let gz = flate2::write::GzEncoder::new(
        fs::File::create(path).unwrap(),
        flate2::Compression::default(),
    );
    let mut tar = tar::Builder::new(gz);
    let mut header = tar::Header::new_gnu();
    header.set_size(5);
    header.set_mode(0o644);
    header.set_cksum();
    tar.append_data(&mut header, "photos/a.txt", &b"hello"[..])
        .unwrap();
    tar.into_inner().unwrap().finish().unwrap().flush().unwrap();
}

#[rstest]
#[case("Game.AppImage", ELF, 0o755, true, Some(true))]
#[case("download", ELF, 0o644, true, Some(false))]
#[case("run.sh", b"#!/bin/sh\necho hi\n", 0o755, true, Some(true))]
#[case("notes.txt", b"hello", 0o644, false, Some(false))]
#[case("movie.mp4", MP4, 0o755, false, Some(true))]
fn programs_are_told_by_their_contents_and_the_owners_execute_bit(
    #[case] name: &str,
    #[case] contents: &[u8],
    #[case] mode: u32,
    #[case] program: bool,
    #[case] executable: Option<bool>,
) {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), name, contents, mode);
    let facts = facts(tmp.path(), name);
    assert_eq!(facts.program, program, "{name}");
    assert_eq!(facts.executable, executable, "{name}");
}

#[rstest]
#[case("notes.txt", b"plain words\n", true)]
#[case("README", b"no extension, still text", true)]
#[case("data.txt", b"text\0with a nul", false)]
#[case("photo.txt", PNG, false)]
#[case("cut.txt", "caf\u{e9}".as_bytes(), true)]
fn text_is_utf8_without_nul_bytes(#[case] name: &str, #[case] contents: &[u8], #[case] text: bool) {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), name, contents, 0o644);
    assert_eq!(facts(tmp.path(), name).text, text, "{name}");
}

#[rstest]
#[case("TODO", true, false)]
#[case("empty.mp4", true, true)]
fn an_empty_file_is_text_and_keeps_its_name_for_the_rest(
    #[case] name: &str,
    #[case] text: bool,
    #[case] media: bool,
) {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), name, b"", 0o644);
    let facts = facts(tmp.path(), name);
    assert_eq!((facts.text, facts.media), (text, media), "{name}");
}

#[test]
fn a_multibyte_character_cut_by_the_read_still_counts_as_text() {
    let tmp = tempfile::tempdir().unwrap();
    let mut contents = vec![b'a'; (8 << 10) - 1];
    contents.extend("é".as_bytes());
    write(tmp.path(), "long.txt", &contents, 0o644);
    assert!(facts(tmp.path(), "long.txt").text);
}

#[rstest]
#[case("clip", MP4, true)]
#[case("song", b"ID3\x04\0\0\0\0\0\0", true)]
#[case("fake.mp4", b"this is text", false)]
#[case("odd.mkv", b"\x01\x02\x03\x04\x05\0", true)]
#[case("photo.mkv", PNG, false)]
#[case("d.heic", b"\0\0\0\x18ftypheic\0\0\0\0", false)]
#[case("a.avif", b"\0\0\0\x1cftypavif\0\0\0\0", false)]
fn media_is_told_by_contents_and_by_name_only_when_they_are_unknown(
    #[case] name: &str,
    #[case] contents: &[u8],
    #[case] media: bool,
) {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), name, contents, 0o644);
    assert_eq!(facts(tmp.path(), name).media, media, "{name}");
}

#[rstest]
#[case("photo", PNG, true)]
#[case("fake.png", b"not a picture", false)]
#[case(
    "drawing",
    b"<?xml version=\"1.0\"?>\n<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    true
)]
#[case(
    "illustrator",
    b"<?xml version=\"1.0\"?>\n<!-- Generator: Adobe Illustrator -->\n<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\" \"x.dtd\" [\n<!ENTITY ns \"&#38;\">\n]>\n<svg version=\"1.1\">",
    true
)]
#[case(
    "page.html",
    b"<!DOCTYPE html>\n<html><body><svg viewBox=\"0 0 1 1\"></svg></body></html>",
    false
)]
#[case("notes", b"<svgfont is not an svg>", false)]
#[case("d.heic", b"\0\0\0\x18ftypheic", false)]
fn images_are_told_by_their_contents(
    #[case] name: &str,
    #[case] contents: &[u8],
    #[case] viewable: bool,
) {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), name, contents, 0o644);
    assert_eq!(facts(tmp.path(), name).viewable, viewable, "{name}");
}

#[test]
fn archives_are_told_by_their_contents() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source.txt");
    fs::write(&source, "hello").unwrap();
    archive::compress(&[source], &tmp.path().join("backup"), &mut |_| Ok(())).unwrap();
    tar_gz(&tmp.path().join("bundle"));
    write(tmp.path(), "fake.zip", b"just text", 0o644);
    assert!(facts(tmp.path(), "backup").archive);
    assert!(facts(tmp.path(), "bundle").archive);
    assert!(!facts(tmp.path(), "fake.zip").archive);
}

#[rstest]
#[case("game", b"MZ\x90\0", true)]
#[case("app", b"# a comment\n\n[Desktop Entry]\nName=App\n", true)]
#[case("fake.exe", b"plain text", false)]
#[case("fake.desktop", b"[Something Else]\n", false)]
#[case("setup.msi", b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1", true)]
#[case("report.doc", b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1", false)]
fn launchers_are_windows_programs_and_desktop_entries_by_contents(
    #[case] name: &str,
    #[case] contents: &[u8],
    #[case] launcher: bool,
) {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), name, contents, 0o644);
    assert_eq!(facts(tmp.path(), name).launcher, launcher, "{name}");
}

#[test]
fn a_pipe_is_never_opened_and_is_judged_by_its_name() {
    let tmp = tempfile::tempdir().unwrap();
    let pipe = tmp.path().join("stream.zip");
    let made = std::process::Command::new("mkfifo")
        .arg(&pipe)
        .status()
        .unwrap();
    assert!(made.success());
    let facts = facts(tmp.path(), "stream.zip");
    assert!(facts.archive);
    assert!(!facts.text);
}
