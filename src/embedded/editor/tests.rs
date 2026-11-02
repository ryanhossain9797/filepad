use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;

use super::{Editor, MAX_SIZE};

fn open(path: &Path) -> Editor {
    Editor::open(path, "file".into()).unwrap()
}

#[test]
fn crlf_files_are_edited_with_lf_and_saved_with_crlf() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("dos.txt");
    fs::write(&path, "one\r\ntwo\r\n").unwrap();
    let mut editor = open(&path);
    assert_eq!(editor.text, "one\ntwo\n");
    editor.text.push_str("three\n");
    assert!(editor.is_dirty());
    editor.save().unwrap();
    assert!(!editor.is_dirty());
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "one\r\ntwo\r\nthree\r\n"
    );
}

#[test]
fn mixed_line_endings_are_kept_as_they_are() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("mixed.txt");
    fs::write(&path, "one\r\ntwo\nthree").unwrap();
    let mut editor = open(&path);
    assert_eq!(editor.text, "one\r\ntwo\nthree");
    editor.save().unwrap();
    assert_eq!(fs::read_to_string(&path).unwrap(), "one\r\ntwo\nthree");
}

#[test]
fn saving_keeps_permissions_and_follows_symlinks() {
    let tmp = tempfile::tempdir().unwrap();
    let target = tmp.path().join("script.sh");
    fs::write(&target, "echo hi\n").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o750)).unwrap();
    let link = tmp.path().join("link.sh");
    symlink(&target, &link).unwrap();
    let mut editor = open(&link);
    editor.text.push_str("echo bye\n");
    editor.save().unwrap();
    assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(fs::read_to_string(&target).unwrap(), "echo hi\necho bye\n");
    let mode = fs::metadata(&target).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o750);
    assert!(!tmp.path().join("script.sh.filepad-part").exists());
}

#[test]
fn read_only_files_are_never_replaced() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("locked.txt");
    fs::write(&path, "original").unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).unwrap();
    let mut editor = open(&path);
    if !editor.read_only {
        return;
    }
    assert!(editor.title().contains("read-only"));
    editor.text.push_str(" changed");
    assert!(editor.save().is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "original");
}

#[test]
fn binary_and_oversized_files_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let binary = tmp.path().join("binary");
    fs::write(&binary, [0xff, 0xfe, 0x00]).unwrap();
    assert!(Editor::open(&binary, "binary".into()).is_err());
    let big = tmp.path().join("big.txt");
    fs::write(&big, "x".repeat(usize::try_from(MAX_SIZE).unwrap() + 1)).unwrap();
    assert!(Editor::open(&big, "big.txt".into()).is_err());
    assert!(Editor::open(tmp.path(), "folder".into()).is_err());
}
