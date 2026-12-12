use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

use rstest::rstest;

use super::Facts;
use crate::files::entries::load_dir;
use crate::files::file_type::FileType;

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

#[rstest]
#[case("Game.AppImage", b"\x7fELF\x02\x01", 0o755, true, Some(true))]
#[case("download.AppImage", b"\x7fELF\x02\x01", 0o644, true, Some(false))]
#[case("run.sh", b"#!/bin/sh\necho hi\n", 0o755, true, Some(true))]
#[case("notes.txt", b"hello", 0o644, false, Some(false))]
#[case("movie.mp4", b"\0\0\0\x18ftypmp42", 0o755, false, Some(true))]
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
#[case("game.desktop", true)]
#[case("Setup.EXE", true)]
#[case("installer.msi", true)]
#[case("Game.AppImage", false)]
#[case("notes.txt", false)]
fn launchers_are_desktop_files_and_windows_programs(#[case] name: &str, #[case] launcher: bool) {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), name, b"", 0o644);
    assert_eq!(facts(tmp.path(), name).launcher, launcher, "{name}");
}

#[test]
fn archives_images_and_types_come_from_the_entry() {
    let tmp = tempfile::tempdir().unwrap();
    write(tmp.path(), "photos.tar.gz", b"", 0o644);
    write(tmp.path(), "a.png", b"", 0o644);
    write(tmp.path(), "d.heic", b"", 0o644);
    let archive = facts(tmp.path(), "photos.tar.gz");
    assert!(archive.archive && archive.file_type == FileType::Archive);
    assert!(facts(tmp.path(), "a.png").viewable);
    let heic = facts(tmp.path(), "d.heic");
    assert!(!heic.viewable && heic.file_type == FileType::Image);
}
