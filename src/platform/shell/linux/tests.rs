use std::fs;

use super::{env_args, quoted, runnable};

#[test]
fn quotes_paths_for_the_shell() {
    assert_eq!(quoted(b"/home/deck"), b"'/home/deck'");
    assert_eq!(quoted(b"it's here"), b"'it'\\''s here'");
    assert_eq!(quoted(b"$HOME `x` \\"), b"'$HOME `x` \\'");
    assert_eq!(quoted(&[b'a', 0xff]), [b'\'', b'a', 0xff, b'\'']);
}

#[test]
fn removals_come_before_settings_and_the_shell_comes_last() {
    let changes = [
        ("LD_PRELOAD", Some("/usr/lib/libmine.so".to_owned())),
        ("WINIT_X11_SCALE_FACTOR", None),
    ];
    assert_eq!(
        env_args(&changes, "/bin/bash".to_owned()),
        [
            "-u",
            "WINIT_X11_SCALE_FACTOR",
            "LD_PRELOAD=/usr/lib/libmine.so",
            "TERM=xterm-256color",
            "COLORTERM=truecolor",
            "/bin/bash",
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
fn env_really_removes_and_sets_for_the_shell() {
    let args = env_args(&[("FILEPAD_TEST_GONE", None)], "/bin/sh".to_owned());
    let output = std::process::Command::new("env")
        .args(args)
        .args(["-c", "echo ${FILEPAD_TEST_GONE-unset} $TERM"])
        .env("FILEPAD_TEST_GONE", "here")
        .output()
        .unwrap();
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "unset xterm-256color\n"
    );
}
