use std::fs;
use std::path::Path;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use super::Lister;

fn wait(lister: &Lister) -> super::Listed {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        if let Some(listed) = lister.poll() {
            return listed;
        }
        assert!(Instant::now() < deadline, "the listing never arrived");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_folder_is_listed_in_the_background_with_its_resolved_path() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join("real")).unwrap();
    fs::write(tmp.path().join("real/a.txt"), "x").unwrap();
    std::os::unix::fs::symlink(tmp.path().join("real"), tmp.path().join("link")).unwrap();
    let mut lister = Lister::spawn(egui::Context::default());
    lister.request(7, tmp.path().join("link"));
    let listed = wait(&lister);
    assert_eq!(listed.id, 7);
    let folder = listed.result.unwrap();
    assert!(folder.entries.iter().any(|e| e.name == "a.txt"));
    assert_eq!(
        folder.resolved,
        fs::canonicalize(tmp.path().join("real")).unwrap()
    );
}

#[test]
fn a_missing_folder_reports_that_it_isnt_there() {
    let tmp = tempfile::tempdir().unwrap();
    let mut lister = Lister::spawn(egui::Context::default());
    lister.request(1, tmp.path().join("missing"));
    let listed = wait(&lister);
    assert_eq!(listed.id, 1);
    assert_eq!(listed.gone.as_deref(), Some(tmp.path()));
    let err = listed.result.err().unwrap();
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound, "{err}");
}

#[test]
fn a_gone_folder_names_the_nearest_folder_left_and_an_unreadable_one_names_none() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join("kept")).unwrap();
    let mut lister = Lister::spawn(egui::Context::default());
    lister.request(1, tmp.path().join("kept/gone/deeper"));
    let listed = wait(&lister);
    assert!(listed.result.is_err());
    assert_eq!(listed.gone, Some(tmp.path().join("kept")));
    let locked = tmp.path().join("locked");
    fs::create_dir(&locked).unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).unwrap();
    lister.request(2, locked.clone());
    let listed = wait(&lister);
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755)).unwrap();
    assert!(listed.result.is_err());
    assert_eq!(listed.gone, None);
}

#[test]
fn requests_superseded_while_queued_are_skipped() {
    fn slow(dir: &std::path::Path) -> std::io::Result<Vec<crate::files::entries::Entry>> {
        std::thread::sleep(Duration::from_millis(200));
        crate::files::entries::load_dir(dir)
    }
    let tmp = tempfile::tempdir().unwrap();
    let mut lister = Lister::spawn_with(egui::Context::default(), slow);
    for id in 1..=4 {
        lister.request(id, tmp.path().to_path_buf());
    }
    let mut ids = Vec::new();
    let deadline = Instant::now() + Duration::from_secs(5);
    while ids.last() != Some(&4) {
        assert!(Instant::now() < deadline);
        if let Some(listed) = lister.poll() {
            ids.push(listed.id);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!ids.contains(&2) && !ids.contains(&3), "{ids:?}");
}

#[test]
fn the_watch_is_live_before_the_folder_is_read() {
    let tmp = tempfile::tempdir().unwrap();
    let (read, was_read) = mpsc::channel();
    let (release, gate) = mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let mut lister = Lister::spawn_with(egui::Context::default(), move |dir: &Path| {
        let entries = crate::files::entries::load_dir(dir);
        let _ = read.send(());
        let _ = gate.lock().unwrap().recv();
        entries
    });
    lister.request(1, tmp.path().to_path_buf());
    was_read.recv_timeout(Duration::from_secs(10)).unwrap();
    fs::write(tmp.path().join("late.txt"), "x").unwrap();
    release.send(()).unwrap();
    let listed = wait(&lister);
    assert_eq!(listed.id, 1);
    let folder = listed.result.unwrap();
    assert!(!folder.entries.iter().any(|e| e.name == "late.txt"));
    let deadline = Instant::now() + Duration::from_secs(10);
    while !lister.take_changed() {
        assert!(Instant::now() < deadline, "the change was never noticed");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn listing_the_trash_watches_its_info_folder() {
    crate::files::trash::tests::in_own_trash(
        "files::listing::tests::listing_the_trash_watches_its_info_folder",
        |_| {
            let info = crate::files::trash::home().join("info");
            fs::create_dir_all(&info).unwrap();
            let mut lister = Lister::spawn(egui::Context::default());
            lister.request_trash(1);
            let listed = wait(&lister);
            assert_eq!(listed.id, 1);
            assert!(listed.result.is_ok());
            assert!(!lister.take_changed());
            fs::write(info.join("x.trashinfo"), "[Trash Info]\n").unwrap();
            let deadline = Instant::now() + Duration::from_secs(10);
            while !lister.take_changed() {
                assert!(
                    Instant::now() < deadline,
                    "the trash change was never noticed"
                );
                std::thread::sleep(Duration::from_millis(10));
            }
        },
    );
}

#[test]
fn a_stuck_listing_never_holds_up_the_next_and_its_late_result_is_dropped() {
    let tmp = tempfile::tempdir().unwrap();
    fs::create_dir(tmp.path().join("stuck")).unwrap();
    fs::create_dir(tmp.path().join("next")).unwrap();
    let (read, was_read) = mpsc::channel();
    let (release, gate) = mpsc::channel::<()>();
    let (done, finished) = mpsc::channel();
    let gate = std::sync::Mutex::new(gate);
    let mut lister = Lister::spawn_with(egui::Context::default(), move |dir: &Path| {
        if !dir.ends_with("stuck") {
            return crate::files::entries::load_dir(dir);
        }
        let _ = read.send(());
        let _ = gate.lock().unwrap().recv();
        let entries = crate::files::entries::load_dir(dir);
        let _ = done.send(());
        entries
    });
    lister.request(1, tmp.path().join("stuck"));
    was_read.recv_timeout(Duration::from_secs(10)).unwrap();
    lister.request(2, tmp.path().join("next"));
    let listed = wait(&lister);
    assert_eq!(listed.id, 2);
    assert!(listed.result.is_ok());
    fs::write(tmp.path().join("next/new.txt"), "x").unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !lister.take_changed() {
        assert!(
            Instant::now() < deadline,
            "the new folder's change was never noticed"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    release.send(()).unwrap();
    finished.recv_timeout(Duration::from_secs(10)).unwrap();
    let quiet = Instant::now() + Duration::from_millis(500);
    while Instant::now() < quiet {
        if let Some(late) = lister.poll() {
            panic!("the stuck listing's result {} came through", late.id);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}
