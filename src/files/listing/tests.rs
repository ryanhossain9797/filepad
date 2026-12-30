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

fn counting() -> (
    crate::worker::Wake,
    std::sync::Arc<std::sync::atomic::AtomicUsize>,
) {
    let count = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let seen = std::sync::Arc::clone(&count);
    let wake: crate::worker::Wake = std::sync::Arc::new(move || {
        seen.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    });
    (wake, count)
}

fn wait_for(count: &std::sync::atomic::AtomicUsize, at_least: usize) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while count.load(std::sync::atomic::Ordering::SeqCst) < at_least {
        assert!(Instant::now() < deadline, "the listings never delivered");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_burst_lists_every_request_but_only_the_newest_result_is_taken() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut releases, mut gates) = (Vec::new(), Vec::new());
    for id in 1..=4 {
        fs::create_dir(tmp.path().join(id.to_string())).unwrap();
        let (release, gate) = mpsc::channel::<()>();
        releases.push(release);
        gates.push(std::sync::Mutex::new(gate));
    }
    let (read, was_read) = mpsc::channel();
    let (wake, delivered) = counting();
    let mut lister = Lister::waking(wake, move |dir: &Path| {
        let id: usize = dir.file_name().unwrap().to_str().unwrap().parse().unwrap();
        let _ = read.send(id);
        let _ = gates[id - 1].lock().unwrap().recv();
        crate::files::entries::load_dir(dir)
    });
    for id in 1..=4 {
        lister.request(id as u64, tmp.path().join(id.to_string()));
    }
    let mut started: Vec<usize> = (0..4)
        .map(|_| was_read.recv_timeout(Duration::from_secs(10)).unwrap())
        .collect();
    started.sort_unstable();
    assert_eq!(started, [1, 2, 3, 4]);
    releases[3].send(()).unwrap();
    wait_for(&delivered, 1);
    assert_eq!(lister.poll().map(|listed| listed.id), Some(4));
    for release in &releases[..3] {
        release.send(()).unwrap();
    }
    wait_for(&delivered, 4);
    if let Some(late) = lister.poll() {
        panic!("the superseded listing {} came through", late.id);
    }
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
    let gate = std::sync::Mutex::new(gate);
    let (wake, delivered) = counting();
    let mut lister = Lister::waking(wake, move |dir: &Path| {
        if !dir.ends_with("stuck") {
            return crate::files::entries::load_dir(dir);
        }
        let _ = read.send(());
        let _ = gate.lock().unwrap().recv();
        crate::files::entries::load_dir(dir)
    });
    lister.request(1, tmp.path().join("stuck"));
    was_read.recv_timeout(Duration::from_secs(10)).unwrap();
    lister.request(2, tmp.path().join("next"));
    let listed = wait(&lister);
    assert_eq!(listed.id, 2);
    assert!(listed.result.is_ok());
    release.send(()).unwrap();
    wait_for(&delivered, 2);
    if let Some(late) = lister.poll() {
        panic!("the stuck listing's result {} came through", late.id);
    }
    fs::write(tmp.path().join("next/new.txt"), "x").unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    while !lister.take_changed() {
        assert!(
            Instant::now() < deadline,
            "the new folder's change was never noticed"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_listing_thread_that_cannot_start_reports_an_error_rather_than_panicking() {
    let mut lister = Lister::spawning(
        std::sync::Arc::new(|| {}),
        crate::files::entries::load_dir,
        |_| Err(std::io::Error::other("no threads left")),
    );
    lister.request(3, std::env::temp_dir());
    let listed = wait(&lister);
    assert_eq!(listed.id, 3);
    assert_eq!(listed.result.err().unwrap().to_string(), "no threads left");
}
