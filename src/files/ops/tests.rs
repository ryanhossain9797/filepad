use std::fs;
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::Path;

use super::{
    Clash, IntoItself, NameError, available, check_name, copy, create, free_name, is_inside,
    move_to, rename, replace_via_part,
};

fn write(path: &Path, text: &str) {
    fs::write(path, text).unwrap();
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

fn tree(root: &Path) -> std::path::PathBuf {
    let dir = root.join("tree");
    fs::create_dir_all(dir.join("sub")).unwrap();
    write(&dir.join("a.txt"), "alpha");
    write(&dir.join("sub/b.txt"), "beta");
    dir
}

fn no_progress() -> impl FnMut(u64) -> io::Result<()> {
    |_| Ok(())
}

#[test]
fn names_that_point_elsewhere_are_refused() {
    for bad in ["", "  ", "a/b", ".", "..", "nul\0"] {
        assert!(check_name(bad).is_err(), "{bad:?}");
    }
    for good in ["a", ".hidden", "with space", "ünïcode"] {
        assert!(check_name(good).is_ok(), "{good:?}");
    }
}

#[test]
fn create_never_replaces_anything() {
    let tmp = tempfile::tempdir().unwrap();
    let file = create(tmp.path(), "new.txt", false).unwrap();
    write(&file, "kept");
    assert_eq!(
        create(tmp.path(), "new.txt", false).unwrap(),
        tmp.path().join("new (2).txt")
    );
    assert_eq!(
        create(tmp.path(), "new.txt", true).unwrap(),
        tmp.path().join("new (3).txt")
    );
    assert_eq!(read(&file), "kept");
    assert!(create(tmp.path(), "folder", true).unwrap().is_dir());
    assert!(available(tmp.path(), "new.txt").is_err());
    assert_eq!(
        available(tmp.path(), "free").unwrap(),
        tmp.path().join("free")
    );
}

#[test]
fn rename_refuses_a_taken_name() {
    let tmp = tempfile::tempdir().unwrap();
    write(&tmp.path().join("a"), "a");
    write(&tmp.path().join("b"), "b");
    assert!(rename(&tmp.path().join("a"), "b").is_err());
    assert_eq!(read(&tmp.path().join("b")), "b");
    assert_eq!(
        rename(&tmp.path().join("a"), "a").unwrap(),
        tmp.path().join("a")
    );
    assert_eq!(
        rename(&tmp.path().join("a"), "c").unwrap(),
        tmp.path().join("c")
    );
    assert_eq!(read(&tmp.path().join("c")), "a");
}

#[test]
fn copy_without_overwrite_never_replaces() {
    let tmp = tempfile::tempdir().unwrap();
    write(&tmp.path().join("from"), "new");
    write(&tmp.path().join("to"), "old");
    assert!(
        copy(
            &tmp.path().join("from"),
            &tmp.path().join("to"),
            false,
            &mut no_progress()
        )
        .is_err()
    );
    assert_eq!(read(&tmp.path().join("to")), "old");
}

#[test]
fn copy_copies_a_tree_and_reports_progress() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tree(tmp.path());
    symlink("a.txt", from.join("link")).unwrap();
    let to = tmp.path().join("copy");
    let mut bytes = 0;
    assert_eq!(
        copy(&from, &to, false, &mut |n| {
            bytes += n;
            Ok(())
        })
        .unwrap(),
        0
    );
    assert_eq!(bytes, 9);
    assert_eq!(read(&to.join("sub/b.txt")), "beta");
    assert_eq!(fs::read_link(to.join("link")).unwrap(), Path::new("a.txt"));
}

#[test]
fn copy_skips_special_files() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tree(tmp.path());
    let _socket = UnixListener::bind(from.join("socket")).unwrap();
    let to = tmp.path().join("copy");
    assert_eq!(copy(&from, &to, false, &mut no_progress()).unwrap(), 1);
    assert!(!to.join("socket").exists());
}

#[test]
fn copy_with_overwrite_replaces_files_and_merges_folders() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tree(tmp.path());
    let to = tmp.path().join("existing");
    fs::create_dir_all(to.join("sub")).unwrap();
    write(&to.join("a.txt"), "old");
    write(&to.join("sub/mine.txt"), "mine");
    copy(&from, &to, true, &mut no_progress()).unwrap();
    assert_eq!(read(&to.join("a.txt")), "alpha");
    assert_eq!(read(&to.join("sub/b.txt")), "beta");
    assert_eq!(read(&to.join("sub/mine.txt")), "mine");
}

#[test]
fn overwrite_replaces_a_symlink_instead_of_writing_through_it() {
    let tmp = tempfile::tempdir().unwrap();
    write(&tmp.path().join("target"), "untouched");
    write(&tmp.path().join("from"), "new");
    symlink(tmp.path().join("target"), tmp.path().join("to")).unwrap();
    copy(
        &tmp.path().join("from"),
        &tmp.path().join("to"),
        true,
        &mut no_progress(),
    )
    .unwrap();
    assert_eq!(read(&tmp.path().join("target")), "untouched");
    assert!(
        !fs::symlink_metadata(tmp.path().join("to"))
            .unwrap()
            .is_symlink()
    );
    assert_eq!(read(&tmp.path().join("to")), "new");
}

#[test]
fn a_file_and_a_folder_never_replace_each_other() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tree(tmp.path());
    write(&tmp.path().join("file"), "file");
    assert!(copy(&folder, &tmp.path().join("file"), true, &mut no_progress()).is_err());
    assert!(copy(&tmp.path().join("file"), &folder, true, &mut no_progress()).is_err());
    assert_eq!(read(&tmp.path().join("file")), "file");
    assert!(folder.join("a.txt").exists());
}

#[test]
fn a_failed_copy_removes_its_partial_result() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tree(tmp.path());
    let locked = from.join("sub/b.txt");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    if fs::read(&locked).is_ok() {
        return;
    }
    let to = tmp.path().join("copy");
    assert!(copy(&from, &to, false, &mut no_progress()).is_err());
    assert!(!to.exists());
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o644)).unwrap();
}

#[test]
fn move_without_overwrite_never_replaces() {
    let tmp = tempfile::tempdir().unwrap();
    write(&tmp.path().join("from"), "new");
    write(&tmp.path().join("to"), "old");
    assert!(
        move_to(
            &tmp.path().join("from"),
            &tmp.path().join("to"),
            false,
            &mut no_progress()
        )
        .is_err()
    );
    assert_eq!(read(&tmp.path().join("from")), "new");
    assert_eq!(read(&tmp.path().join("to")), "old");
}

#[test]
fn move_with_overwrite_merges_folders() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tree(tmp.path());
    let to = tmp.path().join("existing");
    fs::create_dir_all(to.join("sub")).unwrap();
    write(&to.join("sub/mine.txt"), "mine");
    write(&to.join("a.txt"), "old");
    move_to(&from, &to, true, &mut no_progress()).unwrap();
    assert!(!from.exists());
    assert_eq!(read(&to.join("a.txt")), "alpha");
    assert_eq!(read(&to.join("sub/b.txt")), "beta");
    assert_eq!(read(&to.join("sub/mine.txt")), "mine");
}

#[test]
fn free_names_count_up_before_the_extension() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    for name in [
        "photo.jpg",
        "photo (2).jpg",
        "Games",
        ".bashrc",
        "photos.tar.gz",
        "README",
    ] {
        fs::write(dir.join(name), "").unwrap();
    }
    let free = |name: &str| free_name(&dir.join(name)).file_name().unwrap().to_owned();
    assert_eq!(free("photo.jpg"), "photo (3).jpg");
    assert_eq!(free("Games"), "Games (2)");
    assert_eq!(free(".bashrc"), ".bashrc (2)");
    assert_eq!(free("photos.tar.gz"), "photos (2).tar.gz");
    assert_eq!(free("README"), "README (2)");
    assert_eq!(free("new.txt"), "new.txt");
}

#[test]
fn free_names_work_for_names_that_arent_utf8() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join(OsStr::from_bytes(b"caf\xe9.txt"));
    fs::write(&path, "").unwrap();
    let free = free_name(&path);
    assert_eq!(free.file_name().unwrap().as_bytes(), b"caf\xe9 (2).txt");
}

#[test]
fn create_takes_the_next_free_name_instead_of_failing() {
    let tmp = tempfile::tempdir().unwrap();
    let first = create(tmp.path(), "New folder", true).unwrap();
    let second = create(tmp.path(), "New folder", true).unwrap();
    assert_eq!(first, tmp.path().join("New folder"));
    assert_eq!(second, tmp.path().join("New folder (2)"));
    let file = create(tmp.path(), "a.txt", false).unwrap();
    let again = create(tmp.path(), "a.txt", false).unwrap();
    assert_eq!(file, tmp.path().join("a.txt"));
    assert_eq!(again, tmp.path().join("a (2).txt"));
}

#[test]
fn replacing_via_a_part_swaps_the_new_file_in() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("notes.txt");
    write(&target, "old");
    replace_via_part(&target, |part| fs::write(part, "new")).unwrap();
    assert_eq!(fs::read_to_string(&target).unwrap(), "new");
    assert!(!dir.path().join("notes.txt.filepad-part").exists());
}

#[test]
fn a_failed_replace_keeps_the_old_file_and_cleans_up() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("notes.txt");
    write(&target, "old");
    let failed = replace_via_part(&target, |part| {
        fs::write(part, "half")?;
        Err(io::Error::other("disk full"))
    });
    assert!(failed.is_err());
    assert_eq!(fs::read_to_string(&target).unwrap(), "old");
    assert!(!dir.path().join("notes.txt.filepad-part").exists());
}

#[test]
fn a_stale_part_from_a_crash_doesnt_block_the_next_replace() {
    let dir = tempfile::tempdir().unwrap();
    let target = dir.path().join("notes.txt");
    write(&target, "old");
    write(&dir.path().join("notes.txt.filepad-part"), "stale");
    replace_via_part(&target, |part| {
        fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(part)
            .map(drop)
    })
    .unwrap();
    assert_eq!(fs::read_to_string(&target).unwrap(), "");
}

#[test]
fn name_errors_read_as_before() {
    assert_eq!(
        check_name("").unwrap_err().to_string(),
        "The name can't be empty"
    );
    assert_eq!(
        check_name("a/b").unwrap_err().to_string(),
        "The name can't contain /"
    );
    assert_eq!(
        check_name("..").unwrap_err().to_string(),
        "\"..\" isn't allowed as a name"
    );
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("taken"), "");
    let taken = available(dir.path(), "taken").unwrap_err();
    assert!(matches!(&taken, NameError::Taken(name) if name == "taken"));
    assert_eq!(taken.to_string(), "Something called taken is already here");
}

#[test]
fn a_file_over_a_folder_is_a_typed_clash() {
    let dir = tempfile::tempdir().unwrap();
    let from = dir.path().join("from");
    fs::create_dir(&from).unwrap();
    let to = dir.path().join("to");
    write(&to, "");
    let err = copy(&from, &to, true, &mut |_| Ok(())).unwrap_err();
    assert!(matches!(
        err.get_ref().and_then(|e| e.downcast_ref::<Clash>()),
        Some(Clash::FileWithFolder)
    ));
    assert_eq!(err.to_string(), "can't replace a file with a folder");
}

#[test]
fn a_folder_copied_into_itself_through_a_symlink_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let photos = dir.path().join("Photos");
    fs::create_dir_all(photos.join("sub")).unwrap();
    write(&photos.join("a.jpg"), "1234567890");
    symlink(&photos, dir.path().join("link")).unwrap();
    let to = dir.path().join("link/sub/Photos");
    assert!(!to.starts_with(&photos));

    let err = copy(&photos, &to, false, &mut |_| Ok(())).unwrap_err();
    assert!(
        err.get_ref()
            .and_then(|e| e.downcast_ref::<IntoItself>())
            .is_some(),
        "{err}"
    );
    assert!(!photos.join("sub/Photos").exists());
    assert!(copy(&photos, &photos.join("Photos"), false, &mut |_| Ok(())).is_err());
}

#[test]
fn only_a_real_folder_counts_as_containing_itself() {
    let dir = tempfile::tempdir().unwrap();
    let photos = dir.path().join("Photos");
    fs::create_dir_all(photos.join("sub")).unwrap();
    symlink(&photos, dir.path().join("link")).unwrap();
    assert!(is_inside(&photos.join("sub/x"), &photos));
    assert!(!is_inside(&photos.join("sub/x"), &dir.path().join("link")));
    assert!(!is_inside(&dir.path().join("elsewhere"), &photos));
    let copied = copy(
        &dir.path().join("link"),
        &photos.join("sub/link"),
        false,
        &mut |_| Ok(()),
    );
    assert!(copied.is_ok());
    assert!(
        fs::symlink_metadata(photos.join("sub/link"))
            .unwrap()
            .is_symlink()
    );
}

#[test]
fn a_copy_keeps_modification_times_of_files_and_folders() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tree(tmp.path());
    let old = std::time::UNIX_EPOCH + std::time::Duration::from_mins(25_000_000);
    let set = |path: &Path| {
        fs::File::open(path)
            .unwrap()
            .set_times(fs::FileTimes::new().set_modified(old))
            .unwrap();
    };
    set(&from.join("sub/b.txt"));
    set(&from.join("sub"));
    let to = tmp.path().join("copy");
    copy(&from, &to, false, &mut no_progress()).unwrap();
    let modified = |path: &Path| fs::metadata(path).unwrap().modified().unwrap();
    assert_eq!(modified(&to.join("sub/b.txt")), old);
    assert_eq!(modified(&to.join("sub")), old);
}

#[test]
fn a_cancelled_copy_removes_what_it_wrote_and_says_why() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tree(tmp.path());
    fs::write(from.join("big.bin"), vec![7u8; 3 << 20]).unwrap();
    let to = tmp.path().join("copy");
    let mut copied = 0;
    let err = copy(&from, &to, false, &mut |n| {
        copied += n;
        if copied > 0 {
            Err(io::Error::other(super::Cancelled))
        } else {
            Ok(())
        }
    })
    .unwrap_err();
    assert_eq!(err.to_string(), "cancelled");
    assert!(!to.exists());
    assert!(from.join("big.bin").exists());
}

#[test]
fn make_executable_adds_execute_wherever_read_is_allowed() {
    let tmp = tempfile::tempdir().unwrap();
    for (before, after) in [
        (0o644, 0o755),
        (0o600, 0o700),
        (0o640, 0o750),
        (0o200, 0o300),
    ] {
        let file = tmp.path().join(format!("f{before:o}"));
        fs::write(&file, "#!/bin/sh\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(before)).unwrap();
        super::make_executable(&file).unwrap();
        assert_eq!(
            fs::metadata(&file).unwrap().permissions().mode() & 0o777,
            after,
            "{before:o}"
        );
        assert!(super::is_executable(&file));
    }
}
