use std::fs;

use rstest::rstest;

use super::*;

#[test]
fn posix_names_only_refuse_slash_and_nul() {
    assert_eq!(posix_name("a/b"), Some(BadName::Char('/')));
    assert_eq!(posix_name("a\0b"), Some(BadName::Char('\0')));
    assert_eq!(posix_name("con:name?.txt "), None);
}

#[rstest]
#[case("a:b", Some(BadName::Char(':')))]
#[case("a\\b", Some(BadName::Char('\\')))]
#[case("what?", Some(BadName::Char('?')))]
#[case("tab\t", Some(BadName::Char('\t')))]
#[case("CON", Some(BadName::Reserved))]
#[case("nul.txt", Some(BadName::Reserved))]
#[case("Com1", Some(BadName::Reserved))]
#[case("lpt9.log", Some(BadName::Reserved))]
#[case("aux .txt", Some(BadName::Reserved))]
#[case("notes.", Some(BadName::Reserved))]
#[case("notes ", Some(BadName::Reserved))]
#[case("console", None)]
#[case("com0", None)]
#[case("com10", None)]
#[case("lpt", None)]
#[case("notes.txt", None)]
#[case(".bashrc", None)]
#[case("del\u{7f}", None)]
fn windows_names_refuse_its_characters_devices_and_trailing_dots(
    #[case] name: &str,
    #[case] want: Option<BadName>,
) {
    assert_eq!(windows_name(name), want, "{name}");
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
fn a_hard_link_is_the_same_object_and_a_copy_is_not() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("file");
    fs::write(&file, "x").unwrap();
    fs::hard_link(&file, dir.path().join("link")).unwrap();
    fs::copy(&file, dir.path().join("copy")).unwrap();
    let meta = |name| fs::symlink_metadata(dir.path().join(name)).unwrap();
    assert_eq!(identity(&meta("file"), &meta("link")), Identity::Same);
    assert_eq!(identity(&meta("file"), &meta("copy")), Identity::Different);
}

#[test]
fn dotfiles_are_hidden_and_only_files_with_execute_bits_are_executable() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("run");
    fs::write(&file, "#!/bin/sh\n").unwrap();
    assert!(is_hidden(".bashrc", None));
    assert!(!is_hidden("bashrc", fs::metadata(&file).ok().as_ref()));
    assert!(!is_executable(&file, &fs::metadata(&file).unwrap()));
    fs::set_permissions(&file, with_mode(0o755).unwrap()).unwrap();
    assert!(is_executable(&file, &fs::metadata(&file).unwrap()));
    fs::set_permissions(dir.path(), with_mode(0o755).unwrap()).unwrap();
    assert!(!is_executable(
        dir.path(),
        &fs::metadata(dir.path()).unwrap()
    ));
}

#[cfg(target_os = "linux")]
#[test]
fn a_temp_folder_is_local_and_proc_is_not() {
    let tmp = tempfile::tempdir().unwrap();
    assert!(super::is_local(tmp.path()));
    assert!(!super::is_local(Path::new("/proc")));
}
