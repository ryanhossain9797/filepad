use std::fs;
use std::os::fd::AsRawFd;
use std::time::Duration;

use super::Watcher;

fn watches(watcher: &Watcher) -> usize {
    fs::read_to_string(format!("/proc/self/fdinfo/{}", watcher.fd.as_raw_fd()))
        .unwrap()
        .lines()
        .filter(|line| line.starts_with("inotify wd:"))
        .count()
}

#[test]
fn replacing_a_renamed_folder_keeps_one_watch() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("alpha");
    fs::create_dir(&folder).unwrap();
    let watcher = Watcher::new(|| {}).unwrap();
    watcher.watch(&folder).unwrap();
    for i in 0..5 {
        fs::rename(&folder, tmp.path().join(format!("old{i}"))).unwrap();
        fs::create_dir(&folder).unwrap();
        std::thread::sleep(Duration::from_millis(100));
        watcher.watch(&folder).unwrap();
    }
    assert_eq!(watches(&watcher), 1);
}

#[test]
fn replacing_a_deleted_folder_keeps_one_watch() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("alpha");
    fs::create_dir(&folder).unwrap();
    let watcher = Watcher::new(|| {}).unwrap();
    watcher.watch(&folder).unwrap();
    for _ in 0..5 {
        fs::remove_dir(&folder).unwrap();
        fs::create_dir(&folder).unwrap();
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        while watcher.watching() {
            assert!(
                std::time::Instant::now() < deadline,
                "the deletion was never seen"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        watcher.watch(&folder).unwrap();
    }
    assert_eq!(watches(&watcher), 1);
}
