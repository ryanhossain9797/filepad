use std::path::PathBuf;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Duration;

use super::NameApp;

struct Suggesting {
    name: NameApp,
    release: mpsc::Sender<()>,
    woke: mpsc::Receiver<()>,
}

fn suggesting(folder: bool, answer: &str) -> Suggesting {
    let (release, gate) = mpsc::channel::<()>();
    let (wake, woke) = mpsc::channel();
    let wake = Mutex::new(wake);
    let answer = PathBuf::from("/home/deck").join(answer);
    let name = NameApp::suggesting(
        PathBuf::from("/home/deck"),
        folder,
        Arc::new(move || {
            let _ = wake.lock().unwrap().send(());
        }),
        move |_| {
            gate.recv().unwrap();
            answer
        },
    );
    Suggesting {
        name,
        release,
        woke,
    }
}

fn finish(suggesting: &Suggesting) {
    suggesting.release.send(()).unwrap();
    suggesting
        .woke
        .recv_timeout(Duration::from_secs(10))
        .expect("the suggestion never arrived");
}

#[test]
fn a_late_suggestion_fills_an_untouched_field() {
    let mut s = suggesting(true, "New folder (3)");
    assert_eq!(s.name.text, "New folder");
    assert_eq!(s.name.select_chars, Some(10));
    s.name.poll();
    assert_eq!(s.name.text, "New folder");
    finish(&s);
    s.name.poll();
    assert_eq!(s.name.text, "New folder (3)");
    assert_eq!(s.name.select_chars, Some(14));
    assert!(s.name.suggestion.is_none());
}

#[test]
fn a_file_suggestion_selects_its_stem() {
    let mut s = suggesting(false, "New file (2).txt");
    assert_eq!(s.name.text, "New file.txt");
    assert_eq!(s.name.select_chars, Some(8));
    finish(&s);
    s.name.poll();
    assert_eq!(s.name.text, "New file (2).txt");
    assert_eq!(s.name.select_chars, Some(12));
}

#[test]
fn a_late_suggestion_never_replaces_what_was_typed() {
    let mut s = suggesting(true, "New folder (3)");
    s.name.text = "Photos".to_owned();
    s.name.select_chars = None;
    s.name.edited();
    s.release.send(()).unwrap();
    std::thread::sleep(Duration::from_millis(50));
    s.name.poll();
    assert_eq!(s.name.text, "Photos");
    assert_eq!(s.name.select_chars, None);
}
