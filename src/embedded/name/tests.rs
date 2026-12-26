use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use super::NameApp;
use crate::files::ops::NameError;

#[test]
fn new_file_and_new_folder_open_without_a_number_with_the_stem_selected() {
    let folder = NameApp::create(PathBuf::from("/home/deck"), true);
    assert_eq!(folder.text, "New folder");
    assert_eq!(folder.select_chars, Some(10));
    let file = NameApp::create(PathBuf::from("/home/deck"), false);
    assert_eq!(file.text, "New file.txt");
    assert_eq!(file.select_chars, Some(8));
    assert!(!file.creating());
}

fn finished(name: &mut NameApp) -> (String, Result<PathBuf, NameError>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(done) = name.poll() {
            return done;
        }
        assert!(Instant::now() < deadline, "creating never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn creating_runs_once_on_the_worker_with_the_name_as_it_was_submitted() {
    let (release, gate) = mpsc::channel::<()>();
    let gate = Mutex::new(gate);
    let calls = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&calls);
    let mut name = NameApp::create(PathBuf::from("/home/deck"), true);
    name.error = Some("old".to_owned());
    name.creating_with(Arc::new(|| {}), move |dir: &Path, wanted: &str, folder| {
        counted.fetch_add(1, Ordering::SeqCst);
        gate.lock().unwrap().recv().unwrap();
        assert!(folder);
        Ok(dir.join(format!("{wanted} (2)")))
    });
    assert!(name.creating());
    assert_eq!(name.error, None);
    name.creating_with(Arc::new(|| {}), |_: &Path, _: &str, _| {
        panic!("a second create started")
    });
    name.text = "Typed meanwhile".to_owned();
    assert!(name.poll().is_none());
    release.send(()).unwrap();
    let (wanted, result) = finished(&mut name);
    assert_eq!(wanted, "New folder");
    assert_eq!(result.unwrap(), PathBuf::from("/home/deck/New folder (2)"));
    assert!(!name.creating());
    assert_eq!(calls.load(Ordering::SeqCst), 1);
}

#[test]
fn a_crash_while_creating_is_an_error_not_a_hang() {
    let mut name = NameApp::create(PathBuf::from("/home/deck"), false);
    name.creating_with(Arc::new(|| {}), |_: &Path, _: &str, _| panic!("boom"));
    let (wanted, result) = finished(&mut name);
    assert_eq!(wanted, "New file.txt");
    assert_eq!(
        result.unwrap_err().to_string(),
        "Couldn't create New file.txt: creating it crashed"
    );
}
