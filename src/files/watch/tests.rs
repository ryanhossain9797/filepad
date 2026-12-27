use std::fs;
use std::time::{Duration, Instant};

use super::{Changed, Watch};

fn changed_within(changed: &Changed, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if changed.take() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn a_change_by_another_program_is_noticed_once_and_reading_the_folder_isnt_one() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("watched");
    fs::create_dir(&folder).unwrap();
    let names: Vec<String> = (0..20).map(|i| format!("{i}.txt")).collect();
    for name in &names {
        fs::write(tmp.path().join(name), "x").unwrap();
    }
    let mut watch = Watch::new(std::sync::Arc::new(|| {}));
    watch.follow(&folder);
    fs::read_dir(&folder).unwrap().for_each(drop);
    assert!(!changed_within(
        &watch.changed(),
        Duration::from_millis(600)
    ));
    for name in &names {
        fs::rename(tmp.path().join(name), folder.join(name)).unwrap();
    }
    assert!(changed_within(&watch.changed(), Duration::from_secs(5)));
    assert!(!changed_within(
        &watch.changed(),
        Duration::from_millis(600)
    ));
}

#[test]
fn only_the_followed_folder_is_watched() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
    fs::create_dir(&old).unwrap();
    fs::create_dir(&new).unwrap();
    let mut watch = Watch::new(std::sync::Arc::new(|| {}));
    watch.follow(&old);
    watch.follow(&new);
    fs::write(old.join("a.txt"), "x").unwrap();
    assert!(!changed_within(
        &watch.changed(),
        Duration::from_millis(600)
    ));
    fs::write(new.join("b.txt"), "x").unwrap();
    assert!(changed_within(&watch.changed(), Duration::from_secs(5)));
}

fn inotify_instances() -> usize {
    fs::read_dir("/proc/self/fd")
        .unwrap()
        .filter_map(|entry| fs::read_link(entry.ok()?.path()).ok())
        .filter(|target| target.as_os_str() == "anon_inode:inotify")
        .count()
}

#[test]
fn a_dropped_watch_lets_go_of_its_inotify_instance() {
    let tmp = tempfile::tempdir().unwrap();
    let before = inotify_instances();
    for _ in 0..300 {
        let mut watch = Watch::new(std::sync::Arc::new(|| {}));
        watch.follow(tmp.path());
    }
    assert!(inotify_instances() < before + 100);
    let mut watch = Watch::new(std::sync::Arc::new(|| {}));
    watch.follow(tmp.path());
    fs::write(tmp.path().join("a.txt"), "x").unwrap();
    assert!(changed_within(&watch.changed(), Duration::from_secs(5)));
}

#[test]
fn a_replaced_folder_is_watched_again_and_the_old_one_no_longer_counts() {
    let tmp = tempfile::tempdir().unwrap();
    let (folder, old) = (tmp.path().join("alpha"), tmp.path().join("old"));
    fs::create_dir(&folder).unwrap();
    let mut watch = Watch::new(std::sync::Arc::new(|| {}));
    watch.follow(&folder);
    fs::rename(&folder, &old).unwrap();
    fs::create_dir(&folder).unwrap();
    assert!(changed_within(&watch.changed(), Duration::from_secs(5)));
    watch.follow(&folder);
    fs::write(old.join("a.txt"), "x").unwrap();
    assert!(!changed_within(
        &watch.changed(),
        Duration::from_millis(600)
    ));
    fs::write(folder.join("b.txt"), "x").unwrap();
    assert!(changed_within(&watch.changed(), Duration::from_secs(5)));
}

#[test]
fn a_deleted_folder_made_again_is_watched_again_even_with_the_same_identity() {
    let tmp = tempfile::tempdir().unwrap();
    let folder = tmp.path().join("alpha");
    fs::create_dir(&folder).unwrap();
    let mut watch = Watch::new(std::sync::Arc::new(|| {}));
    watch.follow(&folder);
    fs::remove_dir(&folder).unwrap();
    assert!(changed_within(&watch.changed(), Duration::from_secs(5)));
    assert!(!watch.watcher.as_ref().unwrap().watching());
    fs::create_dir(&folder).unwrap();
    watch.follow(&folder);
    assert!(watch.watcher.as_ref().unwrap().watching());
    fs::write(folder.join("a.txt"), "x").unwrap();
    assert!(changed_within(&watch.changed(), Duration::from_secs(5)));
}
