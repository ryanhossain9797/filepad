use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use egui::{Color32, ColorImage, TextureHandle};

use super::{Key, Thumbnails};
use crate::files::entries::{Entry, Kind, Object};
use crate::files::file_type::FileType;

fn picture(name: &str, version: u64) -> Entry {
    Entry {
        path: Path::new("/f").join(name),
        name: name.to_owned(),
        hidden: false,
        kind: Kind::File,
        object: Object::Regular,
        file_type: FileType::Image,
        size: 1,
        runnable: false,
        executable: None,
        sniff: false,
        modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(version)),
    }
}

fn pixel() -> ColorImage {
    ColorImage::filled([1, 1], Color32::WHITE)
}

fn frame(thumbnails: &mut Thumbnails, shown: &[&Entry]) -> Vec<Option<TextureHandle>> {
    thumbnails.begin(Path::new("/f"));
    let textures = shown.iter().map(|e| thumbnails.get(e)).collect();
    thumbnails.end();
    textures
}

fn until_shown(thumbnails: &mut Thumbnails, shown: &[&Entry]) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while frame(thumbnails, shown).iter().any(Option::is_none) {
        assert!(Instant::now() < deadline, "the thumbnails never arrived");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn held_back() -> (Thumbnails, mpsc::Sender<()>, Arc<Mutex<Vec<Key>>>) {
    let (release, gate) = mpsc::channel::<()>();
    let gate = Mutex::new(gate);
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&asked);
    let thumbnails = Thumbnails::with_loader(&egui::Context::default(), 2, move |key| {
        seen.lock().unwrap().push(key.clone());
        let _ = gate.lock().unwrap().recv();
        Some(pixel())
    });
    (thumbnails, release, asked)
}

fn until_asked(asked: &Mutex<Vec<Key>>, count: usize) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while asked.lock().unwrap().len() < count {
        assert!(Instant::now() < deadline, "the loader was never asked");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_result_for_a_version_no_longer_shown_never_lands() {
    let (mut thumbnails, release, asked) = held_back();
    let (old, new) = (picture("a.png", 1), picture("a.png", 2));
    frame(&mut thumbnails, &[&old]);
    until_asked(&asked, 1);
    frame(&mut thumbnails, &[&new]);
    release.send(()).unwrap();
    until_asked(&asked, 2);
    for _ in 0..3 {
        frame(&mut thumbnails, &[&new]);
    }
    assert_eq!(thumbnails.held(), 0);
    release.send(()).unwrap();
    until_shown(&mut thumbnails, &[&new]);
    assert_eq!(thumbnails.held(), 1);
}

#[test]
fn a_new_version_replaces_the_old_one() {
    let mut thumbnails = Thumbnails::with_loader(&egui::Context::default(), 8, |_| Some(pixel()));
    let (old, new) = (picture("a.png", 1), picture("a.png", 2));
    until_shown(&mut thumbnails, &[&old]);
    until_shown(&mut thumbnails, &[&new]);
    assert_eq!(thumbnails.held(), 1);
}

#[test]
fn a_result_for_another_folder_never_lands() {
    let (mut thumbnails, release, asked) = held_back();
    frame(&mut thumbnails, &[&picture("a.png", 1)]);
    until_asked(&asked, 1);
    thumbnails.begin(Path::new("/g"));
    thumbnails.end();
    drop(release);
    let deadline = Instant::now() + Duration::from_secs(10);
    while thumbnails.decoded() == 0 {
        assert!(Instant::now() < deadline, "the result never came back");
        thumbnails.begin(Path::new("/g"));
        thumbnails.end();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(thumbnails.held(), 0);
}

#[test]
fn only_the_budget_is_kept_beyond_what_is_shown_and_the_least_recent_goes_first() {
    let mut thumbnails = Thumbnails::with_loader(&egui::Context::default(), 2, |_| Some(pixel()));
    let [a, b, c, d] = ["a.png", "b.png", "c.png", "d.png"].map(|name| picture(name, 1));
    until_shown(&mut thumbnails, &[&a]);
    until_shown(&mut thumbnails, &[&b]);
    until_shown(&mut thumbnails, &[&c]);
    assert_eq!(thumbnails.held(), 2);
    let decoded = thumbnails.decoded();
    until_shown(&mut thumbnails, &[&b]);
    assert_eq!(thumbnails.decoded(), decoded, "b was kept, a went");
    until_shown(&mut thumbnails, &[&a, &c, &d]);
    assert_eq!(thumbnails.held(), 3, "nothing shown is ever dropped");
    frame(&mut thumbnails, &[&d]);
    assert_eq!(thumbnails.held(), 2);
}

#[test]
fn a_still_view_decodes_nothing_more_even_when_a_file_fails() {
    let failing = PathBuf::from("/f/broken.png");
    let mut thumbnails = Thumbnails::with_loader(&egui::Context::default(), 1, move |key| {
        (key.0 != failing).then(pixel)
    });
    let (good, broken) = (picture("good.png", 1), picture("broken.png", 1));
    let deadline = Instant::now() + Duration::from_secs(10);
    while thumbnails.decoded() < 2 {
        assert!(Instant::now() < deadline, "the thumbnails never arrived");
        frame(&mut thumbnails, &[&good, &broken]);
        std::thread::sleep(Duration::from_millis(5));
    }
    for _ in 0..20 {
        let shown = frame(&mut thumbnails, &[&good, &broken]);
        assert!(shown[0].is_some() && shown[1].is_none());
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(thumbnails.decoded(), 2);
}
