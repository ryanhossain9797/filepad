use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::Path;

use super::{Closing, Control, Editor, Error, MAX_SIZE, Outcome};
use crate::embedded::Quit;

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
    if fs::metadata("/proc/self").unwrap().uid() == 0 {
        eprintln!("skipped: root can write to read-only files");
        return;
    }
    assert!(editor.read_only);
    assert!(editor.title().contains("read-only"));
    editor.text.push_str(" changed");
    let err = editor.save().err().unwrap();
    assert!(matches!(err, Error::ReadOnly(_)), "{err:?}");
    assert_eq!(fs::read_to_string(&path).unwrap(), "original");
}

#[test]
fn binary_and_oversized_files_are_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let binary = tmp.path().join("binary");
    fs::write(&binary, [0xff, 0xfe, 0x00]).unwrap();
    let big = tmp.path().join("big.txt");
    fs::write(&big, "x".repeat(usize::try_from(MAX_SIZE).unwrap() + 1)).unwrap();
    let refused = |path: &Path| Editor::open(path, "name".into()).err().unwrap();
    assert!(matches!(refused(&binary), Error::NotText(_)));
    assert!(matches!(refused(&big), Error::TooLarge(_)));
    assert!(matches!(refused(tmp.path()), Error::NotAFile(_)));
}

fn edited(dir: &Path) -> Editor {
    let path = dir.join("notes.txt");
    fs::write(&path, "saved").unwrap();
    let mut editor = open(&path);
    editor.text.push_str(" and more");
    editor
}

#[test]
fn closing_a_clean_editor_or_quitting_it_needs_no_question() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("notes.txt");
    fs::write(&path, "saved").unwrap();
    let mut editor = open(&path);
    assert!(matches!(editor.quit(), Quit::Allowed));
    assert!(editor.typing());
    assert_eq!(
        editor.run(Control::Close),
        Outcome::Close {
            closing: Closing::Screen,
            saved: None
        }
    );
    assert_eq!(
        editor.back(),
        Outcome::Close {
            closing: Closing::Screen,
            saved: None
        }
    );
}

#[test]
fn close_asks_about_unsaved_changes_and_cancel_goes_back_to_editing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut editor = edited(tmp.path());
    assert_eq!(editor.back(), Outcome::Asked);
    assert!(!editor.typing());
    assert_eq!(
        editor.controls(),
        [Control::Save, Control::Discard, Control::Cancel]
    );
    assert_eq!(
        editor.question().as_deref(),
        Some("Save the changes to file?")
    );
    assert_eq!(editor.back(), Outcome::Resumed);
    assert!(editor.typing());
    assert_eq!(
        editor.controls(),
        [Control::Save, Control::Close, Control::Keyboard]
    );
    assert_eq!(editor.question(), None);
    assert_eq!(editor.text, "saved and more");
    assert_eq!(editor.run(Control::Close), Outcome::Asked);
    assert_eq!(editor.run(Control::Cancel), Outcome::Resumed);
    assert!(editor.is_dirty());
}

#[test]
fn save_and_discard_finish_the_close_or_the_quit_that_asked() {
    let tmp = tempfile::tempdir().unwrap();
    let mut editor = edited(tmp.path());
    let Quit::Asked(why) = editor.quit() else {
        panic!("quitting with unsaved changes didn't ask");
    };
    assert_eq!(why, "Save or discard the changes to file before quitting");
    assert_eq!(
        editor.run(Control::Discard),
        Outcome::Close {
            closing: Closing::Quit,
            saved: None
        }
    );
    assert_eq!(
        fs::read_to_string(tmp.path().join("notes.txt")).unwrap(),
        "saved"
    );

    let mut editor = edited(tmp.path());
    assert_eq!(editor.run(Control::Close), Outcome::Asked);
    assert_eq!(
        editor.run(Control::Save),
        Outcome::Close {
            closing: Closing::Screen,
            saved: Some("Saved file".into())
        }
    );
    assert_eq!(
        fs::read_to_string(tmp.path().join("notes.txt")).unwrap(),
        "saved and more"
    );

    let mut editor = edited(tmp.path());
    assert_eq!(editor.run(Control::Close), Outcome::Asked);
    assert!(matches!(editor.quit(), Quit::Asked(_)));
    assert_eq!(
        editor.run(Control::Save),
        Outcome::Close {
            closing: Closing::Quit,
            saved: Some("Saved file".into())
        }
    );
}

#[test]
fn saving_while_editing_stays_open() {
    let tmp = tempfile::tempdir().unwrap();
    let mut editor = edited(tmp.path());
    assert_eq!(
        editor.run(Control::Save),
        Outcome::Saved("Saved file".into())
    );
    assert!(editor.typing());
    assert!(!editor.is_dirty());
}

#[test]
fn a_failed_save_keeps_the_draft_and_the_question() {
    let tmp = tempfile::tempdir().unwrap();
    let mut editor = edited(tmp.path());
    assert!(matches!(editor.quit(), Quit::Asked(_)));
    fs::set_permissions(
        tmp.path().join("notes.txt"),
        fs::Permissions::from_mode(0o444),
    )
    .unwrap();
    assert_eq!(
        editor.run(Control::Save),
        Outcome::Failed("file is read-only".into())
    );
    assert!(!editor.typing());
    assert_eq!(editor.text, "saved and more");
    assert!(editor.is_dirty());
    assert_eq!(
        editor.run(Control::Discard),
        Outcome::Close {
            closing: Closing::Quit,
            saved: None
        }
    );
}
