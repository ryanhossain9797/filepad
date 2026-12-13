use std::fs;

use super::{cd_keys, environment, login_shell, quoted, runnable};

#[test]
fn quotes_paths_for_the_shell() {
    assert_eq!(quoted(b"/home/deck"), b"'/home/deck'");
    assert_eq!(quoted(b"it's here"), b"'it'\\''s here'");
    assert_eq!(quoted(b"$HOME `x` \\"), b"'$HOME `x` \\'");
    assert_eq!(quoted(&[b'a', 0xff]), [b'\'', b'a', 0xff, b'\'']);
}

#[test]
fn names_with_control_characters_are_never_typed() {
    use std::os::unix::ffi::OsStrExt;
    let path = |bytes: &[u8]| std::path::PathBuf::from(std::ffi::OsStr::from_bytes(bytes));
    assert_eq!(cd_keys(&path(b"/a b")).unwrap(), b"\x05\x15 cd -- '/a b'\r");
    for bad in [
        &b"/x\x03y"[..],
        b"/x\ry",
        b"/x\ny",
        b"/x\x1by",
        b"/x\x7fy",
        b"/x\ty",
    ] {
        assert_eq!(cd_keys(&path(bad)), None);
    }
}

#[test]
fn the_shell_gets_the_given_changes_plus_the_terminal_settings() {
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

#[test]
fn the_shell_is_the_one_on_the_account() {
    let accounts = "root:x:0:0:root:/root:/bin/bash\n\
        broken line\n\
        deck:x:1000:1000:Steam Deck User:/home/deck:/usr/bin/zsh\n\
        other:x:1001:1001::/home/other:\n";
    assert_eq!(login_shell(accounts, 1000).as_deref(), Some("/usr/bin/zsh"));
    assert_eq!(login_shell(accounts, 0).as_deref(), Some("/bin/bash"));
    assert_eq!(login_shell(accounts, 1001).as_deref(), Some(""));
    assert_eq!(login_shell(accounts, 4242), None);
}

#[test]
fn a_script_is_typed_quoted_and_kept_in_history() {
    use std::os::unix::ffi::OsStrExt;
    let path = |bytes: &[u8]| std::path::PathBuf::from(std::ffi::OsStr::from_bytes(bytes));
    assert_eq!(
        super::run_keys(&path(b"/home/deck/it's.sh")).unwrap(),
        b"\x05\x15'/home/deck/it'\\''s.sh'\r"
    );
    assert_eq!(super::run_keys(&path(b"/x\ny.sh")), None);
}
