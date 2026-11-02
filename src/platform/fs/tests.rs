use std::fs;

use super::*;

#[test]
fn posix_names_only_refuse_slash_and_nul() {
    assert_eq!(posix_name("a/b"), Some(BadName::Char('/')));
    assert_eq!(posix_name("a\0b"), Some(BadName::Char('\0')));
    assert_eq!(posix_name("con:name?.txt "), None);
}

#[test]
fn windows_names_refuse_its_characters_devices_and_trailing_dots() {
    for (name, c) in [
        ("a:b", ':'),
        ("a\\b", '\\'),
        ("what?", '?'),
        ("tab\t", '\t'),
    ] {
        assert_eq!(windows_name(name), Some(BadName::Char(c)), "{name}");
    }
    for name in [
        "CON", "nul.txt", "Com1", "lpt9.log", "aux .txt", "notes.", "notes ",
    ] {
        assert_eq!(windows_name(name), Some(BadName::Reserved), "{name}");
    }
    for name in [
        "console",
        "com0",
        "com10",
        "lpt",
        "notes.txt",
        ".bashrc",
        "del\u{7f}",
    ] {
        assert_eq!(windows_name(name), None, "{name}");
    }
}

#[test]
fn renaming_never_replaces_what_is_there() {
    let dir = tempfile::tempdir().unwrap();
    let (from, to) = (dir.path().join("a"), dir.path().join("b"));
    fs::write(&from, "a").unwrap();
    fs::write(&to, "b").unwrap();
    let err = rename_no_replace(&from, &to).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(fs::read_to_string(&to).unwrap(), "b");
    fs::remove_file(&to).unwrap();
    rename_no_replace(&from, &to).unwrap();
    assert_eq!(fs::read_to_string(&to).unwrap(), "a");
}

#[test]
fn a_hard_link_is_the_same_entry_and_a_copy_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    fs::write(&file, "x").unwrap();
    fs::hard_link(&file, dir.path().join("link")).unwrap();
    fs::copy(&file, dir.path().join("copy")).unwrap();
    let meta = |name| fs::symlink_metadata(dir.path().join(name)).unwrap();
    assert!(same_entry(&meta("file"), &meta("link")));
    assert!(!same_entry(&meta("file"), &meta("copy")));
}

#[test]
fn a_copied_symlink_points_where_the_original_did() {
    let dir = tempfile::tempdir().unwrap();
    std::os::unix::fs::symlink("target", dir.path().join("link")).unwrap();
    copy_symlink(&dir.path().join("link"), &dir.path().join("copy")).unwrap();
    assert_eq!(
        fs::read_link(dir.path().join("copy")).unwrap(),
        Path::new("target")
    );
}

#[test]
fn dotfiles_are_hidden_and_execute_bits_make_files_executable() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("run");
    fs::write(&file, "#!/bin/sh\n").unwrap();
    assert!(is_hidden(".bashrc", None));
    assert!(!is_hidden("bashrc", fs::metadata(&file).ok().as_ref()));
    assert!(!is_executable(&file, &fs::metadata(&file).unwrap()));
    fs::set_permissions(&file, with_mode(0o755).unwrap()).unwrap();
    assert!(is_executable(&file, &fs::metadata(&file).unwrap()));
    assert!(!is_executable(
        dir.path(),
        &fs::metadata(dir.path()).unwrap()
    ));
    assert_eq!(mode(&fs::metadata(&file).unwrap()).unwrap() & 0o777, 0o755);
}

#[test]
fn bytes_from_other_programs_keep_names_that_arent_utf8() {
    let path = path_from_bytes(b"/media/caf\xe9".to_vec());
    assert_eq!(
        std::os::unix::ffi::OsStrExt::as_bytes(path.as_os_str()),
        b"/media/caf\xe9"
    );
}
