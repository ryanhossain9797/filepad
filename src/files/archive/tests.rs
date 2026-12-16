use std::fs::{self, File};
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rstest::rstest;
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

use super::Format;
use super::Format::{Rar, SevenZ, Single, Tar, Zip};
use super::compression::Compression::{Bzip2, Gzip, Lzip, Lzma, None as Plain, Xz, Zstd};
use super::zip::zip_time;
use super::{Error, Extracted, compress, extract};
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

#[rstest]
#[case("a.zip", Some((Zip, "a")))]
#[case("a.7z", Some((SevenZ, "a")))]
#[case("a.rar", Some((Rar, "a")))]
#[case("a.cbr", Some((Rar, "a")))]
#[case("a.tar", Some((Tar(Plain), "a")))]
#[case("a.tar.gz", Some((Tar(Gzip), "a")))]
#[case("a.tgz", Some((Tar(Gzip), "a")))]
#[case("a.tar.xz", Some((Tar(Xz), "a")))]
#[case("a.txz", Some((Tar(Xz), "a")))]
#[case("a.tar.bz2", Some((Tar(Bzip2), "a")))]
#[case("a.tbz2", Some((Tar(Bzip2), "a")))]
#[case("a.tbz", Some((Tar(Bzip2), "a")))]
#[case("a.tar.zst", Some((Tar(Zstd), "a")))]
#[case("a.tzst", Some((Tar(Zstd), "a")))]
#[case("a.tar.lz", Some((Tar(Lzip), "a")))]
#[case("a.tlz", Some((Tar(Lzip), "a")))]
#[case("a.tar.lzma", Some((Tar(Lzma), "a")))]
#[case("a.cbz", Some((Zip, "a")))]
#[case("a.cb7", Some((SevenZ, "a")))]
#[case("a.cbt", Some((Tar(Plain), "a")))]
#[case("a.gz", Some((Single(Gzip), "a")))]
#[case("a.xz", Some((Single(Xz), "a")))]
#[case("a.bz2", Some((Single(Bzip2), "a")))]
#[case("a.zst", Some((Single(Zstd), "a")))]
#[case("a.lz", Some((Single(Lzip), "a")))]
#[case("a.lzma", Some((Single(Lzma), "a")))]
#[case("Photos.TAR.GZ", Some((Tar(Gzip), "Photos")))]
#[case("issue.CBR", Some((Rar, "issue")))]
#[case("log.txt.Gz", Some((Single(Gzip), "log.txt")))]
#[case("x.gz", Some((Single(Gzip), "x")))]
#[case("my.photos.tar.xz", Some((Tar(Xz), "my.photos")))]
#[case("game.part2.rar", Some((Rar, "game.part2")))]
#[case("game.PART01.RAR", Some((Rar, "game.PART01")))]
#[case("..gz", Some((Single(Gzip), ".")))]
#[case("game.r00", None)]
#[case(".gz", None)]
#[case(".tar.gz", Some((Single(Gzip), ".tar")))]
#[case("notes.txt", None)]
#[case("zip", None)]
#[case("a.zip.txt", None)]
fn archives_are_recognised_by_their_longest_suffix_in_any_case(
    #[case] name: &str,
    #[case] want: Option<(Format, &str)>,
) {
    let got = super::format_of(Path::new(name));
    let got = got.as_ref().map(|(f, stem)| (*f, stem.to_str().unwrap()));
    assert_eq!(got, want, "{name}");
    assert_eq!(
        super::detect(Path::new(name)).is_some(),
        want.is_some(),
        "{name}"
    );
}

#[test]
fn compress_then_extract_gives_the_files_back() {
    let tmp = tempfile::tempdir().unwrap();
    let source = photos(tmp.path());
    let archive = tmp.path().join("photos.zip");
    assert_eq!(compress(&[source], &archive, &mut |_| Ok(())).unwrap(), 0);

    let dest = tmp.path().join("out");
    fs::create_dir(&dest).unwrap();
    let extracted = extract(&archive, &dest, Conflict::Fail, None, &mut |_| Ok(())).unwrap();
    assert_eq!(extracted.output, dest.join("photos"));
    assert_eq!(extracted.skipped_links, 1);
    assert_eq!(extracted.skipped_special, 0);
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
    let zip = zip::ZipArchive::new(File::open(&archive).unwrap()).unwrap();
    let names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    assert!(!names.iter().any(|n| n.contains("socket")), "{names:?}");
    for kept in ["photos/a.txt", "photos/sub/b.txt", "photos/link"] {
        assert!(
            names.iter().any(|n| n == kept),
            "{kept} missing from {names:?}"
        );
    }
}

#[test]
fn a_loose_archive_extracts_into_a_folder_named_after_it() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("notes.zip");
    zip_of(&archive, &[("one.txt", "1"), ("two.txt", "2")]);
    let extracted = extract(&archive, tmp.path(), Conflict::Fail, None, &mut |_| Ok(())).unwrap();
    assert_eq!(extracted.output, tmp.path().join("notes"));
    assert_eq!(read(&tmp.path().join("notes/two.txt")), "2");
}

#[test]
fn extract_without_overwrite_leaves_an_existing_folder_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("notes.zip");
    zip_of(&archive, &[("one.txt", "new")]);
    fs::create_dir(tmp.path().join("notes")).unwrap();
    write(&tmp.path().join("notes/one.txt"), "old");
    assert!(extract(&archive, tmp.path(), Conflict::Fail, None, &mut |_| Ok(())).is_err());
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
    extract(&archive, tmp.path(), Conflict::Overwrite, None, &mut |_| {
        Ok(())
    })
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
    extract(&archive, &inside, Conflict::Fail, None, &mut |_| Ok(())).unwrap();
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
    assert!(extract(&archive, &dest, Conflict::Overwrite, None, &mut |_| Ok(())).is_err());
    assert!(!elsewhere.join("b.txt").exists());
}

#[test]
fn a_failed_extraction_removes_the_folder_it_created() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("broken.zip");
    zip_of(&archive, &[("x", "file"), ("x/y", "under a file")]);
    assert!(extract(&archive, tmp.path(), Conflict::Fail, None, &mut |_| Ok(())).is_err());
    let left: Vec<_> = fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["broken.zip"]);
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
        None,
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(extracted.output, tmp.path().join("photos (2)"));
    assert_eq!(
        fs::read_to_string(tmp.path().join("photos (2)/a.txt")).unwrap(),
        "alpha"
    );
}

#[test]
fn a_zip_with_only_a_dos_time_is_read_as_utc() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("plain.zip");
    let mut zip = ZipWriter::new(File::create(&archive).unwrap());
    let options = SimpleFileOptions::default()
        .last_modified_time(zip::DateTime::from_date_and_time(2017, 7, 14, 2, 40, 0).unwrap());
    zip.start_file("notes.txt", options).unwrap();
    zip.write_all(b"hello").unwrap();
    zip.finish().unwrap();
    let dest = tmp.path().join("out");
    fs::create_dir(&dest).unwrap();
    let extracted = extract(&archive, &dest, Conflict::Fail, None, &mut |_| Ok(())).unwrap();
    let modified = fs::metadata(extracted.output.join("notes.txt"))
        .unwrap()
        .modified()
        .unwrap();
    assert_eq!(modified, at(1_500_000_000));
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
    let extracted = extract(&archive, &dest, Conflict::Fail, None, &mut |_| Ok(())).unwrap();
    let modified = fs::metadata(extracted.output.join("notes.txt"))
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

fn quietly(archive: &Path, dir: &Path, password: Option<&str>) -> Result<Extracted, Error> {
    extract(archive, dir, Conflict::Fail, password, &mut |_| Ok(()))
}

fn tar_bytes(entries: &[(&str, &str)]) -> Vec<u8> {
    let mut builder = tar::Builder::new(Vec::new());
    for (name, text) in entries {
        let mut header = tar::Header::new_gnu();
        header.set_size(text.len() as u64);
        header.set_mode(0o640);
        header.set_mtime(1_500_000_000);
        builder
            .append_data(&mut header, name, text.as_bytes())
            .unwrap();
    }
    builder.into_inner().unwrap()
}

fn gzip(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn xz(data: &[u8]) -> Vec<u8> {
    let mut writer =
        lzma_rust2::XzWriter::new(Vec::new(), lzma_rust2::XzOptions::with_preset(1)).unwrap();
    writer.write_all(data).unwrap();
    writer.finish().unwrap()
}

fn bzip2(data: &[u8]) -> Vec<u8> {
    let mut encoder = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn zstd(data: &[u8]) -> Vec<u8> {
    ruzstd::encoding::compress_to_vec(data, ruzstd::encoding::CompressionLevel::Fastest)
}

fn lzip(data: &[u8]) -> Vec<u8> {
    let mut writer =
        lzma_rust2::LzipWriter::new(Vec::new(), lzma_rust2::LzipOptions::with_preset(1));
    writer.write_all(data).unwrap();
    writer.finish().unwrap()
}

fn lzma(data: &[u8]) -> Vec<u8> {
    let options = lzma_rust2::LzmaOptions::with_preset(1);
    let mut writer =
        lzma_rust2::LzmaWriter::new_use_header(Vec::new(), &options, Some(data.len() as u64))
            .unwrap();
    writer.write_all(data).unwrap();
    writer.finish().unwrap()
}

#[rstest]
#[case("docs.tar", <[u8]>::to_vec)]
#[case("docs.tar.lz", lzip)]
#[case("docs.tar.lzma", lzma)]
#[case("docs.tar.gz", gzip)]
#[case("docs.tar.xz", xz)]
#[case("docs.tar.bz2", bzip2)]
#[case("docs.tar.zst", zstd)]
fn every_tar_flavour_extracts_with_modes_and_times(
    #[case] name: &str,
    #[case] pack: fn(&[u8]) -> Vec<u8>,
) {
    let tar = tar_bytes(&[("docs/a.txt", "alpha"), ("docs/sub/b.txt", "beta")]);
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join(name);
    fs::write(&archive, pack(&tar)).unwrap();
    let extracted = quietly(&archive, tmp.path(), None).unwrap();
    assert_eq!(extracted.output, tmp.path().join("docs"), "{name}");
    assert_eq!(read(&tmp.path().join("docs/sub/b.txt")), "beta", "{name}");
    let meta = fs::metadata(tmp.path().join("docs/a.txt")).unwrap();
    assert_eq!(meta.permissions().mode() & 0o777, 0o640, "{name}");
    assert_eq!(meta.modified().unwrap(), at(1_500_000_000), "{name}");
}

#[test]
fn a_loose_tarball_gets_a_folder_named_without_its_whole_suffix() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("notes.tar.gz");
    fs::write(
        &archive,
        gzip(&tar_bytes(&[("one.txt", "1"), ("two.txt", "2")])),
    )
    .unwrap();
    let extracted = quietly(&archive, tmp.path(), None).unwrap();
    assert_eq!(extracted.output, tmp.path().join("notes"));
    assert_eq!(read(&tmp.path().join("notes/two.txt")), "2");
}

#[test]
fn concatenated_zstd_frames_are_all_read() {
    let tmp = tempfile::tempdir().unwrap();
    let tar = tar_bytes(&[("big/a.txt", &"a".repeat(5000)), ("big/b.txt", "b")]);
    let (first, second) = tar.split_at(4096);
    let mut bytes = zstd(first);
    bytes.extend(zstd(second));
    let archive = tmp.path().join("big.tar.zst");
    fs::write(&archive, bytes).unwrap();
    quietly(&archive, tmp.path(), None).unwrap();
    assert_eq!(read(&tmp.path().join("big/b.txt")), "b");
}

#[test]
fn tar_progress_follows_the_compressed_bytes_read() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("docs.tar.gz");
    let bytes = gzip(&tar_bytes(&[("docs/a.txt", &"x".repeat(100_000))]));
    fs::write(&archive, &bytes).unwrap();
    let mut done = 0;
    extract(&archive, tmp.path(), Conflict::Fail, None, &mut |n| {
        done += n;
        Ok(())
    })
    .unwrap();
    assert_eq!(done, bytes.len() as u64);
}

#[test]
fn tar_links_and_devices_are_skipped_and_traversal_is_ignored() {
    let mut builder = tar::Builder::new(Vec::new());
    let mut header = tar::Header::new_gnu();
    header.set_size(2);
    header.set_mode(0o644);
    builder
        .append_data(&mut header, "ok.txt", &b"ok"[..])
        .unwrap();
    for (kind, name) in [
        (tar::EntryType::Symlink, "soft"),
        (tar::EntryType::Link, "hard"),
        (tar::EntryType::Fifo, "pipe"),
    ] {
        let mut header = tar::Header::new_gnu();
        header.set_entry_type(kind);
        header.set_size(0);
        if kind != tar::EntryType::Fifo {
            header.set_link_name("ok.txt").unwrap();
        }
        builder
            .append_data(&mut header, name, std::io::empty())
            .unwrap();
    }
    let mut header = tar::Header::new_gnu();
    let evil = b"../escaped.txt";
    header.as_old_mut().name[..evil.len()].copy_from_slice(evil);
    header.set_size(1);
    header.set_mode(0o644);
    header.set_cksum();
    builder.append(&header, &b"x"[..]).unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let inside = tmp.path().join("inside");
    fs::create_dir(&inside).unwrap();
    let archive = inside.join("evil.tar");
    fs::write(&archive, builder.into_inner().unwrap()).unwrap();

    let extracted = quietly(&archive, &inside, None).unwrap();
    assert_eq!(extracted.skipped_links, 2);
    assert_eq!(extracted.skipped_special, 1);
    assert_eq!(read(&inside.join("evil/ok.txt")), "ok");
    assert!(!tmp.path().join("escaped.txt").exists());
    assert_eq!(fs::read_dir(inside.join("evil")).unwrap().count(), 1);
}

#[test]
fn a_corrupt_tarball_fails_and_leaves_nothing_behind() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("broken.tar.gz");
    let noise: String = (0u32..60_000)
        .map(|i| char::from(b'a' + (i.wrapping_mul(2_654_435_761) >> 27) as u8 % 26))
        .collect();
    let mut bytes = gzip(&tar_bytes(&[("a.txt", &noise)]));
    bytes.truncate(bytes.len() * 3 / 4);
    fs::write(&archive, bytes).unwrap();
    let err = quietly(&archive, tmp.path(), None).err().unwrap();
    assert!(
        err.to_string().starts_with("not a readable tar archive"),
        "{err}"
    );
    let left: Vec<_> = fs::read_dir(tmp.path()).unwrap().collect();
    assert_eq!(left.len(), 1);
}

fn sevenz(path: &Path, password: Option<&str>, encrypt_header: bool) {
    let mut writer = sevenz_rust2::ArchiveWriter::create(path).unwrap();
    if let Some(password) = password {
        writer.set_content_methods(vec![
            sevenz_rust2::encoder_options::AesEncoderOptions::new(password.into()).into(),
            sevenz_rust2::EncoderMethod::LZMA2.into(),
        ]);
    }
    writer.set_encrypt_header(encrypt_header);
    writer
        .push_archive_entry::<&[u8]>(sevenz_rust2::ArchiveEntry::new_directory("music"), None)
        .unwrap();
    for (name, text) in [("music/a.txt", "alpha"), ("music/sub/b.txt", "beta")] {
        writer
            .push_archive_entry(
                sevenz_rust2::ArchiveEntry::new_file(name),
                Some(text.as_bytes()),
            )
            .unwrap();
    }
    writer.finish().unwrap();
}

#[test]
fn a_7z_archive_extracts() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("music.7z");
    sevenz(&archive, None, false);
    let extracted = quietly(&archive, tmp.path(), None).unwrap();
    assert_eq!(extracted.output, tmp.path().join("music"));
    assert_eq!(read(&tmp.path().join("music/sub/b.txt")), "beta");
    assert_eq!(super::size_of(&archive, None), 9);
}

#[rstest]
#[case::content_encrypted(false)]
#[case::header_encrypted(true)]
fn an_encrypted_7z_asks_for_its_password_and_checks_it(#[case] encrypt_header: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("music.7z");
    sevenz(&archive, Some("hunter2"), encrypt_header);
    assert!(
        matches!(
            quietly(&archive, tmp.path(), None),
            Err(Error::NeedsPassword)
        ),
        "header encrypted: {encrypt_header}"
    );
    for wrong in [
        "nope", "hunter", "Hunter2", "", "x", "hunter22", "pass", "1234",
    ] {
        assert!(
            matches!(
                quietly(&archive, tmp.path(), Some(wrong)),
                Err(Error::WrongPassword)
            ),
            "header encrypted: {encrypt_header}, {wrong:?}"
        );
    }
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    quietly(&archive, tmp.path(), Some("hunter2")).unwrap();
    assert_eq!(read(&tmp.path().join("music/a.txt")), "alpha");
}

fn aes_zip(path: &Path) {
    let options = SimpleFileOptions::default().with_aes_encryption(zip::AesMode::Aes256, "hunter2");
    let mut zip = ZipWriter::new(File::create(path).unwrap());
    zip.start_file("secret/a.txt", options).unwrap();
    zip.write_all(&b"hidden ".repeat(1000)).unwrap();
    zip.finish().unwrap();
}

#[rstest]
#[case::aes(true)]
#[case::zipcrypto(false)]
fn an_encrypted_zip_asks_for_its_password_and_checks_it(#[case] aes: bool) {
    let zipcrypto = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/zipcrypto.zip");
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("secret.zip");
    if aes {
        aes_zip(&archive);
    } else {
        fs::copy(&zipcrypto, &archive).unwrap();
    }
    assert!(matches!(
        quietly(&archive, tmp.path(), None),
        Err(Error::NeedsPassword)
    ));
    for wrong in ["nope", "hunter", "Hunter2", ""] {
        assert!(
            matches!(
                quietly(&archive, tmp.path(), Some(wrong)),
                Err(Error::WrongPassword)
            ),
            "aes: {aes}, {wrong:?}"
        );
    }
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 1);
    quietly(&archive, tmp.path(), Some("hunter2")).unwrap();
    assert_eq!(
        read(&tmp.path().join("secret/a.txt")),
        "hidden ".repeat(1000)
    );
}

#[test]
fn the_staging_folder_is_removed_whatever_happens() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("notes.zip");
    zip_of(&archive, &[("one.txt", "1")]);
    fs::create_dir(tmp.path().join("notes")).unwrap();
    assert!(matches!(
        quietly(&archive, tmp.path(), None),
        Err(Error::Taken(_))
    ));
    quietly(&archive, tmp.path().join("notes").as_path(), None).unwrap();
    let mut names: Vec<_> = fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    names.sort();
    assert_eq!(names, ["notes", "notes.zip"]);
}

#[rstest]
#[case("music.7z")]
#[case("secret.zip")]
fn a_truncated_encrypted_archive_is_unreadable_not_a_wrong_password(#[case] name: &str) {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join(name);
    if name.ends_with("7z") {
        sevenz(&archive, Some("hunter2"), false);
    } else {
        aes_zip(&archive);
    }
    let bytes = fs::read(&archive).unwrap();
    fs::write(&archive, &bytes[..bytes.len() - 20]).unwrap();
    let result = quietly(&archive, tmp.path(), Some("hunter2"));
    assert!(
        matches!(result, Err(Error::Unreadable(..))),
        "{name}: {:?}",
        result.err()
    );
}

#[test]
fn skippable_zstd_frames_are_passed_over() {
    let tmp = tempfile::tempdir().unwrap();
    let mut bytes = vec![0x50, 0x2A, 0x4D, 0x18, 4, 0, 0, 0, 1, 2, 3, 4];
    bytes.extend(zstd(&tar_bytes(&[("docs/a.txt", "alpha")])));
    let archive = tmp.path().join("docs.tar.zst");
    fs::write(&archive, bytes).unwrap();
    quietly(&archive, tmp.path(), None).unwrap();
    assert_eq!(read(&tmp.path().join("docs/a.txt")), "alpha");
}

#[test]
fn an_archive_naming_its_own_staging_folder_cant_lose_its_files() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("x.tar");
    fs::write(&archive, tar_bytes(&[("x.tar.filepad-part/a.txt", "a")])).unwrap();
    let result = extract(&archive, tmp.path(), Conflict::Overwrite, None, &mut |_| {
        Ok(())
    });
    assert!(matches!(result, Err(Error::Taken(_))));
}

#[test]
fn tar_progress_reaches_the_end_of_padded_records() {
    let tmp = tempfile::tempdir().unwrap();
    let mut bytes = tar_bytes(&[("docs/a.txt", "alpha")]);
    bytes.resize(40_960, 0);
    let archive = tmp.path().join("docs.tar");
    fs::write(&archive, &bytes).unwrap();
    let mut done = 0;
    extract(&archive, tmp.path(), Conflict::Fail, None, &mut |n| {
        done += n;
        Ok(())
    })
    .unwrap();
    assert_eq!(done, 40_960);
}

#[test]
fn junk_after_a_tarball_doesnt_fail_it() {
    let tmp = tempfile::tempdir().unwrap();
    let mut bytes = gzip(&tar_bytes(&[("docs/a.txt", "alpha")]));
    bytes.extend(b"trailing junk");
    let archive = tmp.path().join("docs.tar.gz");
    fs::write(&archive, bytes).unwrap();
    quietly(&archive, tmp.path(), None).unwrap();
    assert_eq!(read(&tmp.path().join("docs/a.txt")), "alpha");
}

fn single(tmp: &Path, name: &str, bytes: Vec<u8>) -> std::path::PathBuf {
    let path = tmp.join(name);
    fs::write(&path, bytes).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(at(1_600_000_000))
        .unwrap();
    path
}

#[rstest]
#[case("log.txt.gz", gzip)]
#[case("log.txt.xz", xz)]
#[case("log.txt.bz2", bzip2)]
#[case("log.txt.zst", zstd)]
#[case("log.txt.lz", lzip)]
#[case("log.txt.lzma", lzma)]
fn a_single_compressed_file_comes_out_as_that_file(
    #[case] name: &str,
    #[case] pack: fn(&[u8]) -> Vec<u8>,
) {
    let text = "a line of the log\n".repeat(200);
    let tmp = tempfile::tempdir().unwrap();
    let archive = single(tmp.path(), name, pack(text.as_bytes()));
    let mut read_bytes = 0;
    let extracted = extract(&archive, tmp.path(), Conflict::Fail, None, &mut |n| {
        read_bytes += n;
        Ok(())
    })
    .unwrap();
    assert_eq!(extracted.output, tmp.path().join("log.txt"), "{name}");
    assert_eq!(read(&extracted.output), text, "{name}");
    assert_eq!(read_bytes, fs::metadata(&archive).unwrap().len(), "{name}");
    let meta = fs::metadata(&extracted.output).unwrap();
    assert_eq!(meta.permissions().mode() & 0o777, 0o600, "{name}");
    assert_eq!(meta.modified().unwrap(), at(1_600_000_000), "{name}");
    let left: Vec<_> = fs::read_dir(tmp.path()).unwrap().collect();
    assert_eq!(left.len(), 2, "{name}: only the archive and the file");
}

#[test]
fn a_single_file_follows_the_conflict_choice() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = single(tmp.path(), "notes.gz", gzip(b"new"));
    let notes = tmp.path().join("notes");
    write(&notes, "old");
    let err = quietly(&archive, tmp.path(), None).err().unwrap();
    assert_eq!(err.to_string(), "something called notes is already here");
    assert_eq!(read(&notes), "old");

    let renamed = extract(
        &archive,
        tmp.path(),
        Conflict::Rename,
        None,
        &mut |_| Ok(()),
    )
    .unwrap();
    assert_eq!(renamed.output, tmp.path().join("notes (2)"));
    assert_eq!(read(&renamed.output), "new");

    extract(&archive, tmp.path(), Conflict::Overwrite, None, &mut |_| {
        Ok(())
    })
    .unwrap();
    assert_eq!(read(&notes), "new");

    fs::remove_file(&notes).unwrap();
    fs::create_dir(&notes).unwrap();
    let err = extract(&archive, tmp.path(), Conflict::Overwrite, None, &mut |_| {
        Ok(())
    })
    .err()
    .unwrap();
    assert_eq!(err.to_string(), "can't replace a folder with a file");
    assert!(notes.is_dir());
}

#[test]
fn a_corrupt_compressed_file_fails_and_leaves_nothing_behind() {
    let tmp = tempfile::tempdir().unwrap();
    let mut bytes = gzip(
        "some text that is long enough to matter"
            .repeat(50)
            .as_bytes(),
    );
    let middle = bytes.len() / 2;
    bytes.truncate(middle);
    let archive = single(tmp.path(), "broken.txt.gz", bytes);
    let err = quietly(&archive, tmp.path(), None).err().unwrap();
    assert!(
        err.to_string().starts_with("not a readable gzip archive"),
        "{err}"
    );
    let left: Vec<_> = fs::read_dir(tmp.path()).unwrap().collect();
    assert_eq!(left.len(), 1);
}

#[test]
fn a_compressed_file_with_no_name_left_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = single(tmp.path(), "..gz", gzip(b"x"));
    let err = quietly(&archive, tmp.path(), None).err().unwrap();
    assert!(matches!(err, Error::NotArchive), "{err:?}");
    let left: Vec<_> = fs::read_dir(tmp.path()).unwrap().collect();
    assert_eq!(left.len(), 1);
}

#[test]
fn a_compressed_file_that_cant_be_opened_says_why_rather_than_blaming_it() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = single(tmp.path(), "locked.txt.gz", gzip(b"x"));
    fs::set_permissions(&archive, fs::Permissions::from_mode(0o000)).unwrap();
    let err = quietly(&archive, tmp.path(), None).err().unwrap();
    assert!(
        matches!(&err, Error::Io(io) if io.kind() == std::io::ErrorKind::PermissionDenied),
        "{err:?}"
    );
}

#[test]
fn an_lzma_header_asking_for_too_much_memory_is_unreadable() {
    let tmp = tempfile::tempdir().unwrap();
    let mut header = vec![0x5D];
    header.extend_from_slice(&0xFFFF_FFF0u32.to_le_bytes());
    header.extend_from_slice(&u64::MAX.to_le_bytes());
    header.extend_from_slice(&[0; 16]);
    let archive = single(tmp.path(), "huge.lzma", header);
    let err = quietly(&archive, tmp.path(), None).err().unwrap();
    assert!(
        err.to_string().starts_with("not a readable LZMA archive"),
        "{err}"
    );
}

fn rar_fixture(tmp: &Path, names: &[&str]) {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/rar");
    for name in names {
        fs::copy(data.join(name), tmp.join(name)).unwrap();
    }
}

fn crc(path: &Path) -> u32 {
    let mut crc = flate2::Crc::new();
    crc.update(&fs::read(path).unwrap());
    crc.sum()
}

#[test]
fn a_rar5_archive_extracts_into_a_folder_named_after_it() {
    let tmp = tempfile::tempdir().unwrap();
    rar_fixture(tmp.path(), &["multifile.rar"]);
    let archive = tmp.path().join("multifile.rar");
    let total = super::size_of(&archive, None);
    let mut written = 0;
    let extracted = extract(&archive, tmp.path(), Conflict::Fail, None, &mut |n| {
        written += n;
        Ok(())
    })
    .unwrap();
    assert_eq!(extracted.output, tmp.path().join("multifile"));
    assert_eq!(
        read(&tmp.path().join("multifile/hello.txt")),
        "Hello, RAR 5.0 fixture world.\n"
    );
    assert_eq!(
        fs::metadata(tmp.path().join("multifile/random_4k.bin"))
            .unwrap()
            .len(),
        4096
    );
    assert!(tmp.path().join("multifile/tiny.txt").is_file());
    assert_eq!(total, written);
    assert!(total > 4096);
}

#[test]
fn a_rar3_compressed_archive_extracts() {
    let tmp = tempfile::tempdir().unwrap();
    rar_fixture(tmp.path(), &["compressed_text_rar300.rar"]);
    quietly(
        &tmp.path().join("compressed_text_rar300.rar"),
        tmp.path(),
        None,
    )
    .unwrap();
    assert_eq!(
        crc(&tmp.path().join("compressed_text_rar300/text.txt")),
        0x6a0d_746d
    );
}

#[test]
fn a_multi_part_rar_is_extracted_from_its_first_part_only() {
    let tmp = tempfile::tempdir().unwrap();
    let new = [
        "multivol.part1.rar",
        "multivol.part2.rar",
        "multivol.part3.rar",
    ];
    rar_fixture(tmp.path(), &new);

    let err = quietly(&tmp.path().join(new[1]), tmp.path(), None)
        .err()
        .unwrap();
    assert!(matches!(err, Error::LaterPart), "{err:?}");
    let extracted = quietly(&tmp.path().join(new[0]), tmp.path(), None).unwrap();
    assert_eq!(extracted.output, tmp.path().join("multivol"));
    let size: u64 = fs::read_dir(&extracted.output)
        .unwrap()
        .map(|e| e.unwrap().metadata().unwrap().len())
        .sum();
    assert!(size > 2048, "the set's contents span its parts: {size}");

    fs::remove_file(tmp.path().join(new[2])).unwrap();
    assert!(quietly(&tmp.path().join(new[0]), tmp.path(), None).is_err());
    let left: Vec<_> = fs::read_dir(tmp.path())
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .ends_with(".filepad-part")
        })
        .collect();
    assert!(left.is_empty());
}

#[rstest]
#[case("rar4_password.rar", "file1.txt", "file1\n")]
#[case("rar4_header_encrypted.rar", "file1.txt", "file1\n")]
#[case("password_aes.rar", "hello.txt", "Hello, RAR 5.0 fixture world.\n")]
fn encrypted_rars_ask_for_their_password_and_check_it(
    #[case] name: &str,
    #[case] inside: &str,
    #[case] text: &str,
) {
    let tmp = tempfile::tempdir().unwrap();
    rar_fixture(tmp.path(), &[name]);
    let archive = tmp.path().join(name);
    let err = quietly(&archive, tmp.path(), None).err().unwrap();
    assert!(matches!(err, Error::NeedsPassword), "{name}: {err:?}");
    let err = quietly(&archive, tmp.path(), Some("nope")).err().unwrap();
    assert!(matches!(err, Error::WrongPassword), "{name}: {err:?}");
    let extracted = quietly(&archive, tmp.path(), Some("password")).unwrap();
    assert_eq!(read(&extracted.output.join(inside)), text, "{name}");
}

#[test]
fn cancelling_a_rar_stops_the_decoder_and_leaves_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    rar_fixture(tmp.path(), &["multifile.rar"]);
    let mut calls = 0;
    let err = extract(
        &tmp.path().join("multifile.rar"),
        tmp.path(),
        Conflict::Fail,
        None,
        &mut |_| {
            calls += 1;
            if calls > 1 {
                Err(std::io::Error::other("stop"))
            } else {
                Ok(())
            }
        },
    )
    .err()
    .unwrap();
    assert!(err.to_string().contains("stop"), "{err}");
    let left: Vec<_> = fs::read_dir(tmp.path()).unwrap().collect();
    assert_eq!(left.len(), 1);
}

#[test]
fn a_multi_part_set_is_named_without_its_part_number() {
    use std::ffi::OsStr;
    let stem = |s: &str| super::rar::first_part_stem(OsStr::new(s));
    assert_eq!(stem("game.part1"), "game");
    assert_eq!(stem("game.v2.PART01"), "game.v2");
    assert_eq!(stem("game"), "game");
    assert_eq!(stem("game.party"), "game.party");
    assert_eq!(stem(".part1"), ".part1");
}

#[rstest]
#[case(&["solid.rar"])]
#[case(&["solid_rar300.rar"])]
#[case(&[
    "solid_multivol.part01.rar",
    "solid_multivol.part02.rar",
    "solid_multivol.part03.rar",
    "solid_multivol.part04.rar",
    "solid_multivol.part05.rar",
    "solid_multivol.part06.rar",
])]
fn solid_rars_extract_without_the_decoder_and_writer_waiting_on_each_other(#[case] set: &[&str]) {
    let tmp = tempfile::tempdir().unwrap();
    rar_fixture(tmp.path(), set);
    let (archive, dir) = (tmp.path().join(set[0]), tmp.path().to_path_buf());
    let (send, done) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(quietly(&archive, &dir, None).map(|e| e.output));
    });
    let extracted = done
        .recv_timeout(Duration::from_secs(20))
        .unwrap_or_else(|_| panic!("{}: extraction hung", set[0]))
        .unwrap();
    let files = fs::read_dir(&extracted).unwrap().count();
    assert!(files > 1, "{}: {files} files", set[0]);
}

#[test]
fn a_later_part_is_found_by_name_and_only_for_rars() {
    let first = |name: &str| super::first_part_of(Path::new(name));
    assert_eq!(first("dl/game.part2.rar"), Some("dl/game.part1.rar".into()));
    assert_eq!(first("Game.PART03.RAR"), Some("Game.PART01.RAR".into()));
    assert_eq!(first("game.part10.cbr"), Some("game.part01.cbr".into()));
    assert_eq!(first("dl/game.r00"), Some("dl/game.rar".into()));
    assert_eq!(first("GAME.R12"), Some("GAME.RAR".into()));
    for name in [
        "game.part1.rar",
        "game.part01.rar",
        "game.part0.rar",
        "game.rar",
        "x.part2.zip",
        "game.r",
        "game.rx1",
        ".r00",
    ] {
        assert_eq!(first(name), None, "{name}");
    }
}

#[test]
fn a_single_rar_named_like_a_part_keeps_its_name() {
    let tmp = tempfile::tempdir().unwrap();
    rar_fixture(tmp.path(), &["multifile.rar"]);
    let archive = tmp.path().join("notes.part2.rar");
    fs::rename(tmp.path().join("multifile.rar"), &archive).unwrap();
    let extracted = quietly(&archive, tmp.path(), None).unwrap();
    assert_eq!(extracted.output, tmp.path().join("notes.part2"));
}

#[rstest]
#[case::gzipped_tar_without_a_name("bundle", gzip(&tar_bytes(&[("photos/a.txt", "alpha")])), "photos")]
#[case::gzipped_tar_named_gz("photos.gz", gzip(&tar_bytes(&[("a.txt", "alpha"), ("b.txt", "beta")])), "photos")]
#[case::xz_tar_named_zip("wrong.zip", xz(&tar_bytes(&[("photos/a.txt", "alpha")])), "photos")]
fn the_contents_decide_the_format_whatever_the_name(
    #[case] name: &str,
    #[case] bytes: Vec<u8>,
    #[case] output: &str,
) {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join(name);
    fs::write(&archive, bytes).unwrap();
    let dest = tmp.path().join("out");
    fs::create_dir(&dest).unwrap();
    let extracted = quietly(&archive, &dest, None).unwrap();
    assert_eq!(extracted.output, dest.join(output));
    assert_eq!(read(&dest.join(output).join("a.txt")), "alpha");
}

#[test]
fn a_zip_named_without_an_extension_extracts() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("backup");
    zip_of(&archive, &[("notes/a.txt", "alpha")]);
    let dest = tmp.path().join("out");
    fs::create_dir(&dest).unwrap();
    assert!(super::detect(&archive).is_some());
    assert_eq!(
        quietly(&archive, &dest, None).unwrap().output,
        dest.join("notes")
    );
}

#[test]
fn a_file_named_like_an_archive_that_isnt_one_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("photos.zip");
    write(&archive, "just text");
    assert!(super::detect(&archive).is_none());
    assert!(matches!(
        quietly(&archive, tmp.path(), None),
        Err(Error::NotArchive)
    ));
}

#[test]
fn a_gzipped_single_file_still_comes_out_as_that_file() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("log.txt.gz");
    fs::write(&archive, gzip(b"line\n")).unwrap();
    let dest = tmp.path().join("out");
    fs::create_dir(&dest).unwrap();
    assert_eq!(
        quietly(&archive, &dest, None).unwrap().output,
        dest.join("log.txt")
    );
}

#[test]
fn an_old_tar_without_ustar_named_tar_gz_still_extracts_as_a_folder() {
    let mut builder = tar::Builder::new(Vec::new());
    for name in ["a.txt", "b.txt"] {
        let mut header = tar::Header::new_old();
        header.set_size(5);
        header.set_mode(0o644);
        builder
            .append_data(&mut header, name, &b"alpha"[..])
            .unwrap();
    }
    let bytes = builder.into_inner().unwrap();
    assert_ne!(bytes.get(257..262), Some(&b"ustar"[..]));
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("photos.tar.gz");
    fs::write(&archive, gzip(&bytes)).unwrap();
    let dest = tmp.path().join("out");
    fs::create_dir(&dest).unwrap();
    let extracted = quietly(&archive, &dest, None).unwrap();
    assert_eq!(extracted.output, dest.join("photos"));
    assert_eq!(read(&dest.join("photos").join("b.txt")), "alpha");
}

#[test]
fn a_7z_keeps_its_first_failure_when_stopped_afterwards() {
    let tmp = tempfile::tempdir().unwrap();
    let archive = tmp.path().join("music.7z");
    sevenz(&archive, None, false);
    let mut failed = false;
    let result = extract(&archive, tmp.path(), Conflict::Fail, None, &mut |n| {
        if failed {
            return Err(std::io::Error::other(crate::files::ops::Cancelled));
        }
        if n > 0 {
            failed = true;
            return Err(std::io::Error::other("disk full"));
        }
        Ok(())
    });
    let Err(err) = result else {
        panic!("the 7z extracted");
    };
    assert!(!err.is_cancelled());
    assert_eq!(err.to_string(), "disk full");
    let left: Vec<_> = fs::read_dir(tmp.path()).unwrap().collect();
    assert_eq!(left.len(), 1);
}
