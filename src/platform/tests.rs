use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::time::{Duration, Instant};

use super::run_program;

#[test]
fn a_program_runs_in_its_own_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let program = tmp.path().join("where");
    fs::write(&program, "#!/bin/sh\npwd >here.part && mv here.part here\n").unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    run_program(&program).unwrap();
    let here = tmp.path().join("here");
    let deadline = Instant::now() + Duration::from_secs(10);
    while !here.exists() {
        assert!(Instant::now() < deadline, "the program never ran");
        std::thread::sleep(Duration::from_millis(10));
    }
    let folder = fs::read_to_string(&here).unwrap();
    assert_eq!(
        folder.trim(),
        tmp.path().canonicalize().unwrap().to_str().unwrap()
    );
}

#[test]
fn a_file_that_cant_run_is_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let program = tmp.path().join("text");
    fs::write(&program, "just words\n").unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(run_program(&program).is_err());
}
