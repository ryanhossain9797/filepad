use std::fs;

use super::{environment, quoted, runnable};

#[test]
fn quotes_paths_for_the_shell() {
    assert_eq!(quoted(b"/home/deck"), b"'/home/deck'");
    assert_eq!(quoted(b"it's here"), b"'it'\\''s here'");
    assert_eq!(quoted(b"$HOME `x` \\"), b"'$HOME `x` \\'");
    assert_eq!(quoted(&[b'a', 0xff]), [b'\'', b'a', 0xff, b'\'']);
}

#[test]
fn the_shell_gets_the_cleaned_preload_and_the_terminal_settings() {
    let changes = [("LD_PRELOAD", "/usr/lib/libmine.so".to_owned())];
    assert_eq!(
        environment(&changes),
        [
            ("LD_PRELOAD".to_owned(), "/usr/lib/libmine.so".to_owned()),
            ("TERM".to_owned(), "xterm-256color".to_owned()),
            ("COLORTERM".to_owned(), "truecolor".to_owned()),
        ]
    );
}

#[test]
fn only_a_shell_that_can_run_is_used() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let script = tmp.path().join("sh");
    fs::write(&script, "#!/bin/sh\n").unwrap();
    let path = script.to_str().unwrap();
    fs::set_permissions(&script, fs::Permissions::from_mode(0o644)).unwrap();
    assert!(!runnable(path));
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(runnable(path));
    let odd = tmp.path().join("odd=dir");
    fs::create_dir(&odd).unwrap();
    fs::copy(&script, odd.join("sh")).unwrap();
    assert!(!runnable(odd.join("sh").to_str().unwrap()));
    assert!(!runnable(tmp.path().to_str().unwrap()));
    assert!(!runnable(""));
}
