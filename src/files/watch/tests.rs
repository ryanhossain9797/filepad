use std::fs;
use std::time::{Duration, Instant};

use super::Watch;

fn changed_within(watch: &Watch, limit: Duration) -> bool {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if watch.take_changed() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn a_change_by_another_program_is_noticed_once_and_reading_the_folder_isnt_one() {
    let tmp = tempfile::tempdir().unwrap();
    let mut watch = Watch::new(egui::Context::default());
    watch.follow(tmp.path());
    fs::read_dir(tmp.path()).unwrap().for_each(drop);
    assert!(!changed_within(&watch, Duration::from_millis(600)));
    for i in 0..20 {
        fs::write(tmp.path().join(format!("{i}.txt")), "x").unwrap();
    }
    assert!(changed_within(&watch, Duration::from_secs(5)));
    assert!(!changed_within(&watch, Duration::from_millis(600)));
}

#[test]
fn only_the_followed_folder_is_watched() {
    let tmp = tempfile::tempdir().unwrap();
    let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
    fs::create_dir(&old).unwrap();
    fs::create_dir(&new).unwrap();
    let mut watch = Watch::new(egui::Context::default());
    watch.follow(&old);
    watch.follow(&new);
    fs::write(old.join("a.txt"), "x").unwrap();
    assert!(!changed_within(&watch, Duration::from_millis(600)));
    fs::write(new.join("b.txt"), "x").unwrap();
    assert!(changed_within(&watch, Duration::from_secs(5)));
}
