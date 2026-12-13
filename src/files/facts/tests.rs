use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use rstest::rstest;

use super::Facts;
use crate::files::archive;
use crate::files::entries::{Entry, load_dir};

const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
const MP4: &[u8] = b"\0\0\0\x18ftypmp42\0\0\0\0";
const ELF: &[u8] = b"\x7fELF\x02\x01\x01\0";
const COMPOUND: &[u8] = b"\xD0\xCF\x11\xE0\xA1\xB1\x1A\xE1";

fn entry(dir: &Path, name: &str) -> Entry {
    let entries = load_dir(dir).unwrap();
    entries.into_iter().find(|e| e.name == name).unwrap()
}

fn facts(dir: &Path, name: &str) -> Facts {
    Facts::of(&entry(dir, name), true)
}

fn write(dir: &Path, name: &str, contents: &[u8], mode: u32) {
    let path = dir.join(name);
    fs::write(&path, contents).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(mode)).unwrap();
}

fn one(name: &str, contents: &[u8]) -> Facts {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), name, contents, 0o644);
    facts(tmp.path(), name)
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
#[case("fresh.sh", b"echo hi\n", 0o644, true, Some(false))]
#[case("download", ELF, 0o644, true, Some(false))]
#[case("tool", b"#!/bin/sh\n", 0o755, true, Some(true))]
#[case("README", b"plain words\n", 0o755, false, Some(true))]
#[case("oddly.png", b"#!/bin/sh\n", 0o755, false, Some(true))]
#[case("notes.txt", b"hello", 0o644, false, Some(false))]
fn programs_are_told_by_name_and_read_only_when_the_name_says_nothing(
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

#[test]
fn an_extensionless_file_with_the_execute_bit_is_still_read() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "photo", PNG, 0o755);
    let photo = facts(tmp.path(), "photo");
    assert!(photo.viewable && !photo.text);
}

#[test]
fn a_known_extension_decides_whatever_the_file_holds() {
    let photo_txt = one("photo.txt", PNG);
    assert!(photo_txt.text && !photo_txt.viewable);
    assert!(one("fake.zip", b"just text").archive);
    let fake_mp4 = one("fake.mp4", b"this is text");
    assert!(fake_mp4.media && !fake_mp4.text);
    let photo_mkv = one("photo.mkv", PNG);
    assert!(photo_mkv.media && !photo_mkv.viewable);
    assert!(one("fake.exe", b"plain text").launcher);
    assert!(one("setup.msi", b"anything").launcher);
    assert!(!one("report.doc", COMPOUND).launcher);
    assert!(!one("fake.png", b"not a picture").text);
}

#[rstest]
#[case("README", b"no extension, still text", true)]
#[case(".bashrc", b"alias ll='ls -l'\n", true)]
#[case("notes.cfg2", b"key=value\n", true)]
#[case("data", b"text\0with a nul", false)]
#[case("photo", PNG, false)]
#[case("cut", "caf\u{e9}".as_bytes(), true)]
fn a_name_that_says_nothing_is_text_when_it_reads_as_utf8(
    #[case] name: &str,
    #[case] contents: &[u8],
    #[case] text: bool,
) {
    assert_eq!(one(name, contents).text, text, "{name}");
}

#[test]
fn a_multibyte_character_cut_by_the_read_still_counts_as_text() {
    let mut contents = vec![b'a'; (8 << 10) - 1];
    contents.extend("é".as_bytes());
    assert!(one("long", &contents).text);
}

#[rstest]
#[case("clip", MP4, true)]
#[case("song", b"ID3\x04\0\0\0\0\0\0", true)]
#[case("blob", b"\x01\x02\x03\x04\x05\0", false)]
#[case("d", b"\0\0\0\x18ftypheic\0\0\0\0", false)]
#[case("a", b"\0\0\0\x1cftypavif\0\0\0\0", false)]
fn media_without_a_telling_name_is_told_by_its_contents(
    #[case] name: &str,
    #[case] contents: &[u8],
    #[case] media: bool,
) {
    assert_eq!(one(name, contents).media, media, "{name}");
}

#[test]
fn a_ts_file_is_read_because_it_may_be_video_or_typescript() {
    let recording = one("recording.ts", MP4);
    assert!(recording.media && !recording.text);
    let code = one("index.ts", b"export const x = 1;\n");
    assert!(code.text && !code.media);
}

#[rstest]
#[case("photo", PNG, true)]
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
    "page",
    b"<!DOCTYPE html>\n<html><body><svg viewBox=\"0 0 1 1\"></svg></body></html>",
    false
)]
#[case("notes", b"<svgfont is not an svg>", false)]
#[case("d", b"\0\0\0\x18ftypheic", false)]
fn images_without_a_telling_name_are_told_by_their_contents(
    #[case] name: &str,
    #[case] contents: &[u8],
    #[case] viewable: bool,
) {
    assert_eq!(one(name, contents).viewable, viewable, "{name}");
}

#[test]
fn archives_without_a_telling_name_are_told_by_their_contents() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("source.txt");
    fs::write(&source, "hello").unwrap();
    archive::compress(&[source], &tmp.path().join("backup"), &mut |_| Ok(())).unwrap();
    tar_gz(&tmp.path().join("bundle"));
    write(tmp.path(), "notes", b"just text", 0o644);
    assert!(facts(tmp.path(), "backup").archive);
    assert!(facts(tmp.path(), "bundle").archive);
    assert!(!facts(tmp.path(), "notes").archive);
}

#[rstest]
#[case("game", b"MZ\x90\0", true)]
#[case("app", b"# a comment\n\n[Desktop Entry]\nName=App\n", true)]
#[case("other", b"[Something Else]\n", false)]
fn launchers_without_a_telling_name_are_told_by_their_contents(
    #[case] name: &str,
    #[case] contents: &[u8],
    #[case] launcher: bool,
) {
    assert_eq!(one(name, contents).launcher, launcher, "{name}");
}

#[rstest]
#[case("TODO", true, false)]
#[case("empty.mp4", false, true)]
fn an_empty_file_is_judged_by_its_name(
    #[case] name: &str,
    #[case] text: bool,
    #[case] media: bool,
) {
    let facts = one(name, b"");
    assert_eq!((facts.text, facts.media), (text, media), "{name}");
}

#[test]
fn a_group_is_never_read() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "clip", MP4, 0o644);
    let facts = Facts::of(&entry(tmp.path(), "clip"), false);
    assert!(!facts.media);
    assert!(facts.text);
}

#[test]
fn an_entry_the_listing_marked_unreadable_is_never_read() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "clip", MP4, 0o644);
    let mut clip = entry(tmp.path(), "clip");
    assert!(clip.sniff);
    clip.sniff = false;
    assert!(!Facts::of(&clip, true).media);
}

#[test]
fn a_pipe_is_never_opened_and_is_judged_by_its_name() {
    let tmp = tempfile::tempdir().unwrap();
    for name in ["stream.zip", "stream"] {
        let made = std::process::Command::new("mkfifo")
            .arg(tmp.path().join(name))
            .status()
            .unwrap();
        assert!(made.success());
    }
    let zip = facts(tmp.path(), "stream.zip");
    assert!(zip.archive && !zip.text);
    let bare = entry(tmp.path(), "stream");
    assert!(!bare.sniff);
    assert!(Facts::of(&bare, true).text);
}

#[test]
fn a_symlink_is_read_only_when_its_target_is_on_a_local_filesystem() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "clip.mp4", MP4, 0o644);
    std::os::unix::fs::symlink(tmp.path().join("clip.mp4"), tmp.path().join("local")).unwrap();
    std::os::unix::fs::symlink("/proc/version", tmp.path().join("remote")).unwrap();
    assert!(entry(tmp.path(), "local").sniff);
    assert!(facts(tmp.path(), "local").media);
    let remote = entry(tmp.path(), "remote");
    assert!(remote.kind == crate::files::entries::Kind::File && !remote.sniff);
}

#[test]
fn every_volume_of_an_old_style_rar_set_counts_as_an_archive_in_a_group() {
    let tmp = tempfile::tempdir().unwrap();
    for name in ["game.rar", "game.r00", "game.R01"] {
        write(tmp.path(), name, b"Rar!\x1a\x07\0", 0o644);
    }
    for name in ["game.rar", "game.r00", "game.R01"] {
        assert!(Facts::of(&entry(tmp.path(), name), false).archive, "{name}");
    }
}
