use std::fs::{self, File};
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::{compress, extract, zip_time};
use crate::files::ops::Conflict;

fn at(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

fn date(time: zip::DateTime) -> (u16, u8, u8, u8, u8, u8) {
    (
        time.year(),
        time.month(),
        time.day(),
        time.hour(),
        time.minute(),
        time.second(),
    )
}

fn write(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

fn photos(root: &Path) -> std::path::PathBuf {
    let dir = root.join("photos");
    fs::create_dir_all(dir.join("sub")).unwrap();
    write(&dir.join("a.txt"), "alpha");
    fs::set_permissions(dir.join("a.txt"), fs::Permissions::from_mode(0o755)).unwrap();
    write(&dir.join("sub/b.txt"), "beta");
    symlink("a.txt", dir.join("link")).unwrap();
    dir
}

fn zip_of(path: &Path, entries: &[(&str, &str)]) {
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    for (name, text) in entries {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
}

#[test]
fn zip_time_converts_utc_dates() {
    assert_eq!(
        date(zip_time(at(315_532_800)).unwrap()),
        (1980, 1, 1, 0, 0, 0)
    );
    assert_eq!(
        date(zip_time(at(951_827_696)).unwrap()),
        (2000, 2, 29, 12, 34, 56)
    );
    assert_eq!(
        date(zip_time(at(1_735_689_598)).unwrap()),
        (2024, 12, 31, 23, 59, 58)
    );
}

#[test]
fn zip_time_refuses_dates_zip_cant_store() {
    assert!(zip_time(at(315_532_798)).is_none());
    assert!(zip_time(at(4_354_819_200)).is_none());
    assert!(zip_time(UNIX_EPOCH - Duration::from_secs(1)).is_none());
}

#[test]
fn compress_then_extract_gives_the_files_back() {
    let tmp = tempfile::tempdir().unwrap();
    let source = photos(tmp.path());
    let archive = tmp.path().join("photos.zip");
    assert_eq!(compress(&[source], &archive, &mut |_| Ok(())).unwrap(), 0);

    let dest = tmp.path().join("out");
    fs::create_dir(&dest).unwrap();
    let extracted = extract(
        &archive,
        &dest,
        Conflict::Fail,
        &mut |_| {},
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(extracted.folder, dest.join("photos"));
    assert_eq!(extracted.skipped_links, 1);
    assert_eq!(read(&dest.join("photos/a.txt")), "alpha");
    assert_eq!(read(&dest.join("photos/sub/b.txt")), "beta");
    let mode = fs::metadata(dest.join("photos/a.txt"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o755);
    assert!(fs::symlink_metadata(dest.join("photos/link")).is_err());
}

#[test]
fn compress_never_replaces_an_existing_zip() {
    let tmp = tempfile::tempdir().unwrap();
    let source = photos(tmp.path());
    let archive = tmp.path().join("photos.zip");
    write(&archive, "keep me");
    assert!(compress(&[source], &archive, &mut |_| Ok(())).is_err());
    assert_eq!(read(&archive), "keep me");
}

#[test]
fn compress_skips_special_files() {
    let tmp = tempfile::tempdir().unwrap();
    let source = photos(tmp.path());
    let _socket = UnixListener::bind(source.join("socket")).unwrap();
    let archive = tmp.path().join("photos.zip");
    assert_eq!(compress(&[source], &archive, &mut |_| Ok(())).unwrap(), 1);
}

#[test]
fn a_loose_archive_extracts_into_a_folder_named_after_it() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("notes.zip");
    zip_of(&archive, &[("one.txt", "1"), ("two.txt", "2")]);
    let extracted = extract(
        &archive,
        tmp.path(),
        Conflict::Fail,
        &mut |_| {},
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(extracted.folder, tmp.path().join("notes"));
    assert_eq!(read(&tmp.path().join("notes/two.txt")), "2");
}

#[test]
fn extract_without_overwrite_leaves_an_existing_folder_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("notes.zip");
    zip_of(&archive, &[("one.txt", "new")]);
    fs::create_dir(tmp.path().join("notes")).unwrap();
    write(&tmp.path().join("notes/one.txt"), "old");
    assert!(
        extract(
            &archive,
            tmp.path(),
            Conflict::Fail,
            &mut |_| {},
            &mut |_| Ok(())
        )
        .is_err()
    );
    assert_eq!(read(&tmp.path().join("notes/one.txt")), "old");
}

#[test]
fn extract_with_overwrite_replaces_files_and_keeps_the_rest() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("notes.zip");
    zip_of(&archive, &[("one.txt", "new")]);
    fs::create_dir(tmp.path().join("notes")).unwrap();
    write(&tmp.path().join("notes/one.txt"), "old");
    write(&tmp.path().join("notes/mine.txt"), "mine");
    extract(
        &archive,
        tmp.path(),
        Conflict::Overwrite,
        &mut |_| {},
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(read(&tmp.path().join("notes/one.txt")), "new");
    assert_eq!(read(&tmp.path().join("notes/mine.txt")), "mine");
}

#[test]
fn path_traversal_entries_are_ignored() {
    let tmp = tempfile::tempdir().unwrap();
    let inside = tmp.path().join("inside");
    fs::create_dir(&inside).unwrap();
    let archive = inside.join("evil.zip");
    zip_of(&archive, &[("../escaped.txt", "x"), ("ok.txt", "ok")]);
    extract(&archive, &inside, Conflict::Fail, &mut |_| {}, &mut |_| {
        Ok(())
    })
    .unwrap();
    assert!(!tmp.path().join("escaped.txt").exists());
    assert!(!inside.join("escaped.txt").exists());
    assert_eq!(read(&inside.join("evil/ok.txt")), "ok");
}

#[test]
fn a_symlink_in_the_destination_cant_redirect_files() {
    let tmp = tempfile::tempdir().unwrap();
    let elsewhere = tmp.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    let dest = tmp.path().join("dest");
    fs::create_dir_all(dest.join("notes")).unwrap();
    symlink(&elsewhere, dest.join("notes/sub")).unwrap();
    let archive = tmp.path().join("notes.zip");
    zip_of(&archive, &[("notes/sub/b.txt", "b")]);
    assert!(
        extract(
            &archive,
            &dest,
            Conflict::Overwrite,
            &mut |_| {},
            &mut |_| Ok(())
        )
        .is_err()
    );
    assert!(!elsewhere.join("b.txt").exists());
}

#[test]
fn a_failed_extraction_removes_the_folder_it_created() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("broken.zip");
    zip_of(&archive, &[("x", "file"), ("x/y", "under a file")]);
    assert!(
        extract(
            &archive,
            tmp.path(),
            Conflict::Fail,
            &mut |_| {},
            &mut |_| Ok(())
        )
        .is_err()
    );
    assert!(!tmp.path().join("broken").exists());
}

#[test]
fn extract_with_rename_uses_a_free_folder_name() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("photos");
    fs::create_dir(&source).unwrap();
    fs::write(source.join("a.txt"), "alpha").unwrap();
    let archive = tmp.path().join("photos.zip");
    compress(&[source.join("a.txt")], &archive, &mut |_| Ok(())).unwrap();
    let extracted = extract(
        &archive,
        tmp.path(),
        Conflict::Rename,
        &mut |_| {},
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(extracted.folder, tmp.path().join("photos (2)"));
    assert_eq!(
        fs::read_to_string(tmp.path().join("photos (2)/a.txt")).unwrap(),
        "alpha"
    );
    assert!(!source.join("photos").exists());
}

#[test]
fn the_destination_is_claimed_before_anything_is_written() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join("notes")).unwrap();
    let archive = tmp.path().join("notes.zip");
    zip_of(&archive, &[("one.txt", "1")]);
    let mut claimed = Vec::new();
    extract(
        &archive,
        tmp.path(),
        Conflict::Rename,
        &mut |folder| claimed.push((folder.to_path_buf(), folder.exists())),
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(claimed, [(tmp.path().join("notes (2)"), false)]);

    let mut claimed = Vec::new();
    extract(
        &archive,
        tmp.path(),
        Conflict::Overwrite,
        &mut |folder| claimed.push((folder.to_path_buf(), folder.join("one.txt").exists())),
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(claimed, [(tmp.path().join("notes"), false)]);
}

#[test]
fn extracted_files_keep_the_time_stored_in_the_zip() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("notes.txt");
    write(&source, "hello");
    let old = at(1_500_000_000);
    File::options()
        .write(true)
        .open(&source)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(old))
        .unwrap();
    let archive = tmp.path().join("notes.zip");
    compress(&[source], &archive, &mut |_| Ok(())).unwrap();
    let dest = tmp.path().join("out");
    fs::create_dir(&dest).unwrap();
    let extracted = extract(
        &archive,
        &dest,
        Conflict::Fail,
        &mut |_| {},
        &mut |_| Ok(()),
    )
    .unwrap();
    let modified = fs::metadata(extracted.folder.join("notes.txt"))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(modified, old);
}

#[test]
fn the_utc_extended_timestamp_wins_over_the_local_dos_time() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("foreign.zip");
    let mut zip = ZipWriter::new(File::create(&archive).unwrap());
    let mut options = zip::write::FullFileOptions::default()
        .last_modified_time(zip::DateTime::from_date_and_time(2017, 7, 14, 9, 40, 0).unwrap());
    let utc: u32 = 1_500_000_000;
    let mut field = vec![1];
    field.extend_from_slice(&utc.to_le_bytes());
    options.add_extra_field(0x5455, field, false).unwrap();
    zip.start_file("notes.txt", options).unwrap();
    zip.write_all(b"hello").unwrap();
    zip.finish().unwrap();
    let dest = tmp.path().join("out");
    fs::create_dir(&dest).unwrap();
    let extracted = extract(
        &archive,
        &dest,
        Conflict::Fail,
        &mut |_| {},
        &mut |_| Ok(()),
    )
    .unwrap();
    let modified = fs::metadata(extracted.folder.join("notes.txt"))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(modified, at(u64::from(utc)));
}

#[test]
fn compress_writes_the_utc_extended_timestamp() {
    let tmp = tempfile::tempdir().unwrap();
    let source = tmp.path().join("notes.txt");
    write(&source, "hello");
    File::options()
        .write(true)
        .open(&source)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(at(1_500_000_000)))
        .unwrap();
    let archive = tmp.path().join("notes.zip");
    compress(&[source], &archive, &mut |_| Ok(())).unwrap();
    let mut zip = zip::ZipArchive::new(File::open(&archive).unwrap()).unwrap();
    let entry = zip.by_index(0).unwrap();
    let stored = entry.extra_data_fields().find_map(|field| match field {
        zip::ExtraField::ExtendedTimestamp(times) => times.mod_time(),
        _ => None,
    });
    assert_eq!(stored, Some(1_500_000_000));
}
