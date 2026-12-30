use std::fs;
use std::io;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::os::unix::net::UnixListener;
use std::path::Path;

use rstest::rstest;

use super::{
    Clash, IntoItself, Moved, NameError, available, check_name, copy, create, free_name, is_inside,
    is_script, move_to, rename, replace_via_part,
};

fn move_by_copy(
    from: &Path,
    to: &Path,
    overwrite: bool,
    progress: &mut dyn FnMut(u64) -> io::Result<()>,
) -> io::Result<Moved> {
    super::move_by_copy(from, to, overwrite, progress, &mut false)
}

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
fn names_that_point_elsewhere_are_refused_and_say_why() {
    for (name, want) in [
        ("", Some("The name can't be empty")),
        ("  ", Some("The name can't be empty")),
        ("a/b", Some("The name can't contain /")),
        ("nul\0", Some("The name can't contain \\u{0}")),
        (".", Some("\".\" isn't allowed as a name")),
        ("..", Some("\"..\" isn't allowed as a name")),
        ("a", None),
        (".hidden", None),
        ("with space", None),
        ("ünïcode", None),
    ] {
        let got = check_name(name).err().map(|e| e.to_string());
        assert_eq!(got.as_deref(), want, "{name:?}");
    }
    let dir = tempfile::tempdir().unwrap();
    write(&dir.path().join("taken"), "");
    let taken = available(dir.path(), "taken").unwrap_err();
    assert!(matches!(&taken, NameError::Taken(name) if name == "taken"));
    assert_eq!(taken.to_string(), "Something called taken is already here");
    assert!(available(dir.path(), "a/b").is_err());
    assert_eq!(
        available(dir.path(), "free").unwrap(),
        dir.path().join("free")
    );
}

#[test]
fn create_takes_the_next_free_name_and_never_replaces_anything() {
    let tmp = tempfile::tempdir().unwrap();
    let file = create(tmp.path(), "new.txt", false).unwrap();
    assert_eq!(file, tmp.path().join("new.txt"));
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
    let first = create(tmp.path(), "New folder", true).unwrap();
    assert_eq!(first, tmp.path().join("New folder"));
    assert!(first.is_dir());
    assert_eq!(
        create(tmp.path(), "New folder", true).unwrap(),
        tmp.path().join("New folder (2)")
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
fn a_failed_copy_never_removes_what_another_program_put_in_its_place() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("a.txt");
    write(&from, "ours");
    let to = tmp.path().join("b.txt");
    let err = copy(&from, &to, false, &mut |_| {
        if !to.exists() {
            write(&to, "theirs");
        }
        Ok(())
    })
    .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(read(&to), "theirs");
}

#[test]
fn a_cancelled_copy_removes_only_what_it_wrote() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tree(tmp.path());
    let to = tmp.path().join("copy");
    let theirs = to.join("theirs.txt");
    let err = copy(&from, &to, false, &mut |n| {
        if n == 0 {
            return Ok(());
        }
        write(&theirs, "theirs");
        Err(io::ErrorKind::Interrupted.into())
    })
    .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    assert_eq!(read(&theirs), "theirs");
    assert_eq!(fs::read_dir(&to).unwrap().count(), 1);
}

#[test]
fn a_cancelled_copy_never_deletes_through_a_folder_swapped_for_a_link() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("from");
    fs::create_dir_all(from.join("sub")).unwrap();
    write(&from.join("sub/a.txt"), "ours");
    write(&from.join("sub/b.txt"), "ours");
    let outside = tmp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    write(&outside.join("a.txt"), "theirs");
    write(&outside.join("b.txt"), "theirs");
    let to = tmp.path().join("copy");
    let mut files = 0;
    let err = copy(&from, &to, false, &mut |n| {
        if n == 0 {
            return Ok(());
        }
        files += 1;
        if files < 2 {
            return Ok(());
        }
        fs::rename(to.join("sub"), tmp.path().join("aside")).unwrap();
        symlink(&outside, to.join("sub")).unwrap();
        Err(io::ErrorKind::Interrupted.into())
    })
    .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    assert_eq!(read(&outside.join("a.txt")), "theirs");
    assert_eq!(read(&outside.join("b.txt")), "theirs");
}

#[test]
fn a_cancelled_merge_never_deletes_a_file_renamed_over_its_partial_copy() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("from");
    fs::create_dir(&from).unwrap();
    write(&from.join("new.txt"), "ours");
    let to = tmp.path().join("to");
    fs::create_dir(&to).unwrap();
    let theirs = tmp.path().join("theirs.txt");
    let err = copy(&from, &to, true, &mut |n| {
        if n == 0 {
            return Ok(());
        }
        write(&theirs, "theirs");
        fs::rename(&theirs, to.join("new.txt")).unwrap();
        Err(io::ErrorKind::Interrupted.into())
    })
    .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    assert_eq!(read(&to.join("new.txt")), "theirs");
}

#[test]
fn moving_a_folder_onto_itself_through_a_link_keeps_it() {
    let tmp = tempfile::tempdir().unwrap();
    let alpha = tmp.path().join("alpha");
    fs::create_dir_all(alpha.join("tree/inner/empty")).unwrap();
    symlink(&alpha, tmp.path().join("beta")).unwrap();
    let moved = move_to(
        &alpha.join("tree"),
        &tmp.path().join("beta/tree"),
        true,
        &mut no_progress(),
    )
    .unwrap();
    assert_eq!(moved, Moved::default());
    assert!(alpha.join("tree/inner/empty").is_dir());
}

#[test]
fn a_folder_merge_stops_between_children_once_cancelled() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("from");
    fs::create_dir_all(from.join("sub")).unwrap();
    for name in ["a", "b", "c", "sub/d", "sub/e"] {
        write(&from.join(name), name);
    }
    let to = tmp.path().join("to");
    fs::create_dir_all(to.join("sub")).unwrap();
    let mut checks = 0;
    let err = move_to(&from, &to, true, &mut |n| {
        if n == 0 {
            checks += 1;
            if checks > 3 {
                return Err(io::ErrorKind::Interrupted.into());
            }
        }
        Ok(())
    })
    .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::Interrupted);
    let names = |dir: &Path| walk(dir);
    let (moved, kept) = (names(&to), names(&from));
    assert_eq!(moved.len() + kept.len(), 5);
    assert!(!moved.is_empty() && !kept.is_empty());
}

fn walk(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walk(&path));
        } else {
            files.push(path);
        }
    }
    files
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
    let file = tmp.path().join("file");
    write(&file, "file");
    for (from, to, why) in [
        (&folder, &file, "can't replace a file with a folder"),
        (&file, &folder, "can't replace a folder with a file"),
    ] {
        let err = copy(from, to, true, &mut no_progress()).unwrap_err();
        let clash = err.get_ref().and_then(|e| e.downcast_ref::<Clash>());
        assert_eq!(clash.map(ToString::to_string).as_deref(), Some(why));
    }
    assert_eq!(read(&file), "file");
    assert!(folder.join("a.txt").exists());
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

#[rstest]
#[case(0o644, 0o755)]
#[case(0o600, 0o700)]
#[case(0o640, 0o750)]
#[case(0o200, 0o300)]
fn make_executable_adds_execute_wherever_read_is_allowed(#[case] before: u32, #[case] after: u32) {
    let tmp = tempfile::tempdir().unwrap();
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

#[rstest]
#[case("tool", b"#!/usr/bin/env python3\n", true)]
#[case("setup.sh", b"echo no shebang\n", true)]
#[case("setup.BASH", b"echo no shebang\n", true)]
#[case("game.AppImage", b"\x7fELF", false)]
#[case("fake.AppImage", b"plain text", false)]
#[case("tool.py", b"print(1)\n", false)]
fn a_script_starts_with_a_shebang_or_is_named_as_a_shell_script(
    #[case] name: &str,
    #[case] contents: &[u8],
    #[case] script: bool,
) {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join(name);
    fs::write(&path, contents).unwrap();
    assert_eq!(is_script(&path), script, "{name}");
}

#[test]
fn a_move_across_drives_moves_everything_it_copied() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tree(tmp.path());
    let to = tmp.path().join("moved");
    assert_eq!(
        move_by_copy(&from, &to, false, &mut no_progress()).unwrap(),
        Moved::default()
    );
    assert!(!from.exists());
    assert_eq!(read(&to.join("a.txt")), "alpha");
    assert_eq!(read(&to.join("sub/b.txt")), "beta");
}

#[test]
fn a_file_added_to_the_source_during_a_move_across_drives_is_kept() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tree(tmp.path());
    let to = tmp.path().join("moved");
    let late = from.join("sub/late.txt");
    let copying_b = to.join("sub/b.txt");
    let mut added = false;
    let moved = move_by_copy(&from, &to, false, &mut |_| {
        if copying_b.exists() && !added {
            write(&late, "arrived late");
            added = true;
        }
        Ok(())
    })
    .unwrap();
    assert!(added);
    let kept: Vec<String> = [late.clone(), to.join("sub/late.txt")]
        .iter()
        .filter_map(|path| fs::read_to_string(path).ok())
        .collect();
    assert_eq!(kept, ["arrived late"]);
    assert_eq!(moved.left, late.exists());
    assert_eq!(read(&to.join("a.txt")), "alpha");
    assert!(!from.join("a.txt").exists());
}

#[test]
fn a_special_file_skipped_by_a_move_across_drives_stays_where_it_was() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tree(tmp.path());
    let socket = from.join("sub/socket");
    let _listener = UnixListener::bind(&socket).unwrap();
    let to = tmp.path().join("moved");
    assert_eq!(
        move_by_copy(&from, &to, false, &mut no_progress()).unwrap(),
        Moved {
            skipped: 1,
            left: true
        }
    );
    assert!(fs::symlink_metadata(&socket).is_ok());
    assert!(!from.join("a.txt").exists() && !from.join("sub/b.txt").exists());
    assert_eq!(read(&to.join("sub/b.txt")), "beta");
}

#[test]
fn a_merge_that_leaves_the_source_behind_fails() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("from");
    let to = tmp.path().join("to");
    fs::create_dir_all(from.join("tree")).unwrap();
    fs::create_dir_all(to.join("tree")).unwrap();
    write(&from.join("tree/a"), "linked");
    fs::hard_link(from.join("tree/a"), to.join("tree/a")).unwrap();
    let err = move_to(
        &from.join("tree"),
        &to.join("tree"),
        true,
        &mut no_progress(),
    )
    .unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::DirectoryNotEmpty);
    assert_eq!(read(&from.join("tree/a")), "linked");
    assert_eq!(read(&to.join("tree/a")), "linked");
}

#[test]
fn a_move_across_drives_moves_hard_links_to_one_file() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tmp.path().join("links");
    fs::create_dir(&from).unwrap();
    write(&from.join("one"), "shared");
    fs::hard_link(from.join("one"), from.join("two")).unwrap();
    let to = tmp.path().join("moved");
    assert_eq!(
        move_by_copy(&from, &to, false, &mut no_progress()).unwrap(),
        Moved::default()
    );
    assert!(!from.exists());
    assert_eq!(read(&to.join("one")), "shared");
    assert_eq!(read(&to.join("two")), "shared");
}

#[test]
fn a_move_across_drives_never_deletes_through_a_folder_swapped_for_a_link() {
    let tmp = tempfile::tempdir().unwrap();
    let from = tree(tmp.path());
    let elsewhere = tmp.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    write(&elsewhere.join("b.txt"), "unrelated");
    let to = tmp.path().join("moved");
    let copying_b = to.join("sub/b.txt");
    let mut swapped = false;
    let moved = move_by_copy(&from, &to, false, &mut |n| {
        if n > 0 && copying_b.exists() && !swapped {
            fs::rename(from.join("sub"), from.join("aside")).unwrap();
            std::os::unix::fs::symlink(&elsewhere, from.join("sub")).unwrap();
            swapped = true;
        }
        Ok(())
    })
    .unwrap();
    assert!(swapped);
    assert_eq!(read(&elsewhere.join("b.txt")), "unrelated");
    assert_eq!(read(&from.join("aside/b.txt")), "beta");
    assert_eq!(read(&to.join("sub/b.txt")), "beta");
    assert!(moved.left);
}

#[rstest]
#[case::edited_in_place(false)]
#[case::replaced(true)]
fn a_file_changed_during_a_move_across_drives_is_kept(#[case] replace: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let from = tree(tmp.path());
    let b = from.join("sub/b.txt");
    let old = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    fs::File::options()
        .write(true)
        .open(&b)
        .unwrap()
        .set_modified(old)
        .unwrap();
    let to = tmp.path().join("moved");
    let copying_b = to.join("sub/b.txt");
    let mut changed = false;
    let moved = move_by_copy(&from, &to, false, &mut |n| {
        if n > 0 && copying_b.exists() && !changed {
            if replace {
                write(&from.join("sub/b.new"), "BETA");
                fs::rename(from.join("sub/b.new"), &b).unwrap();
            } else {
                fs::write(&b, "BETA").unwrap();
            }
            changed = true;
        }
        Ok(())
    })
    .unwrap();
    assert!(changed);
    assert_eq!(read(&b), "BETA");
    assert_eq!(read(&to.join("sub/b.txt")), "beta");
    assert!(moved.left);
}

#[rstest]
#[case::relocated(false)]
#[case::linked_elsewhere(true)]
fn a_move_across_drives_keeps_its_sources_when_a_folder_was_swapped_for_a_link(
    #[case] linked: bool,
) {
    let tmp = tempfile::tempdir().unwrap();
    let from = tree(tmp.path());
    let elsewhere = tmp.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    if linked {
        fs::hard_link(from.join("sub/b.txt"), elsewhere.join("b.txt")).unwrap();
    }
    let to = tmp.path().join("moved");
    let copying_b = to.join("sub/b.txt");
    let mut swapped = false;
    let moved = move_by_copy(&from, &to, false, &mut |n| {
        if n > 0 && copying_b.exists() && !swapped {
            let aside = if linked {
                from.join("aside")
            } else {
                fs::remove_dir(&elsewhere).unwrap();
                elsewhere.clone()
            };
            fs::rename(from.join("sub"), &aside).unwrap();
            let target = if linked { &elsewhere } else { &aside };
            std::os::unix::fs::symlink(target, from.join("sub")).unwrap();
            swapped = true;
        }
        Ok(())
    })
    .unwrap();
    assert!(swapped);
    assert_eq!(read(&elsewhere.join("b.txt")), "beta");
    assert_eq!(read(&to.join("sub/b.txt")), "beta");
    assert!(moved.left);
}

#[rstest]
#[case::same(crate::platform::fs::Identity::Same, Some(true))]
#[case::different(crate::platform::fs::Identity::Different, Some(false))]
#[case::unknown(crate::platform::fs::Identity::Unknown, None)]
fn a_merge_goes_ahead_only_once_it_knows_the_folders_apart(
    #[case] identity: crate::platform::fs::Identity,
    #[case] itself: Option<bool>,
) {
    let decided = super::merges_into_itself(identity);
    assert_eq!(decided.as_ref().ok().copied(), itself);
    if let Err(err) = decided {
        assert!(
            err.into_inner()
                .unwrap()
                .downcast::<super::Unproven>()
                .is_ok()
        );
    }
}

#[rstest]
#[case::same(crate::platform::fs::Identity::Same, true)]
#[case::different(crate::platform::fs::Identity::Different, false)]
#[case::unknown(crate::platform::fs::Identity::Unknown, false)]
fn a_moved_source_is_removed_only_when_it_is_provably_what_was_copied(
    #[case] identity: crate::platform::fs::Identity,
    #[case] removed: bool,
) {
    let tmp = tempfile::tempdir().unwrap();
    write(&tmp.path().join("a"), "alpha");
    let meta = fs::symlink_metadata(tmp.path().join("a")).unwrap();
    assert_eq!(super::kept(identity, &meta, &meta), removed);
}

#[test]
fn a_move_across_drives_counts_as_moved_only_once_its_copy_is_complete() {
    let tmp = tempfile::tempdir().unwrap();
    let (from, to) = (tmp.path().join("from"), tmp.path().join("to"));
    fs::create_dir(&from).unwrap();
    write(&from.join("a.txt"), "a");
    write(&from.join("b.txt"), "b");

    let mut changed = false;
    let mut stop = |n: u64| {
        if n > 0 {
            Err(io::Error::other("stopped"))
        } else {
            Ok(())
        }
    };
    assert!(super::move_by_copy(&from, &to, false, &mut stop, &mut changed).is_err());
    assert!(
        !changed,
        "a copy that failed and was cleaned up moved nothing"
    );
    assert!(!to.exists());

    super::move_by_copy(&from, &to, false, &mut |_| Ok(()), &mut changed).unwrap();
    assert!(changed);
    assert!(!from.exists());
}

#[test]
fn counting_a_folder_size_stops_at_the_next_entry_once_stopped() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("many");
    fs::create_dir(&dir).unwrap();
    for i in 0..256 {
        fs::write(dir.join(format!("{i}.txt")), "x").unwrap();
    }
    let polls = std::cell::Cell::new(0);
    let stopped = || {
        polls.set(polls.get() + 1);
        polls.get() > 3
    };
    let err = super::size_of(&dir, &stopped).unwrap_err();
    assert!(super::is_cancelled(&err));
    assert_eq!(polls.get(), 4);
    assert_eq!(super::size_of(&dir, &|| false).unwrap(), 256);
}
