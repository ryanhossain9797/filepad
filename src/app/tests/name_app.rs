use super::*;

#[test]
fn new_folder_opens_the_name_app_and_creates_it() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, Right, A]);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Name(_))));
    pad.presses(&[Up; 5]);
    pad.press(A);
    assert!(pad.app().app().is_none());
    assert!(pad.path("New folder").is_dir());
    assert_eq!(pad.selected_name(), "New folder");
}

#[test]
fn new_folder_opens_without_a_number_and_takes_the_next_free_name_at_create() {
    let mut pad = Pad::new(|home| {
        folders(home);
        fs::create_dir(home.join("New folder")).unwrap();
    });
    pad.presses(&[Up, Right, Right, A]);
    let Some(EmbeddedApp::Name(name)) = pad.app().app() else {
        panic!("the Name app didn't open");
    };
    assert_eq!(name.text, "New folder");
    pad.presses(&[Right; 7]);
    pad.press(A);
    assert!(pad.app().app().is_none());
    assert!(pad.path("New folder (2)").is_dir());
    assert_eq!(pad.selected_name(), "New folder (2)");
    assert_eq!(
        pad.notice().as_deref(),
        Some("Created New folder (2) (New folder was taken)")
    );
}

#[test]
fn create_runs_on_a_worker_and_the_controls_wait_for_it() {
    let mut pad = Pad::new(folders);
    let (release, gate) = std::sync::mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = std::sync::Arc::clone(&calls);
    let mut name = crate::embedded::NameApp::create(pad.home.path().to_owned(), true);
    name.text = "Photos".to_owned();
    name.start_with(crate::embedded::wake(&pad.harness.ctx), move |dir, name| {
        counted.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        gate.lock().unwrap().recv().unwrap();
        crate::files::ops::create(dir, name, true)
    });
    pad.harness.state_mut().open_app(EmbeddedApp::Name(name));
    pad.harness.run_steps(2);
    for button in [B, B, A, B] {
        for pressed in [true, false] {
            pad.buttons.send(PadEvent { button, pressed }).unwrap();
            pad.harness.run_steps(2);
        }
    }
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Name(name)) if name.busy()));
    assert!(!pad.path("Photos").exists());
    release.send(()).unwrap();
    pad.settle();
    assert!(pad.app().app().is_none());
    assert!(pad.path("Photos").is_dir());
    assert_eq!(pad.selected_name(), "Photos");
    assert_eq!(pad.notice().as_deref(), Some("Created Photos"));
    assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
}

#[test]
fn enter_while_a_rename_runs_never_closes_it() {
    let mut pad = Pad::new(|home| {
        folders(home);
        fs::write(home.join("note.txt"), "note").unwrap();
    });
    let (release, gate) = mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let from = pad.path("note.txt");
    let mut name = crate::embedded::NameApp::rename(from.clone(), "note.txt".to_owned(), true);
    name.text = "renamed.txt".to_owned();
    name.start_with(crate::embedded::wake(&pad.harness.ctx), move |_, wanted| {
        gate.lock().unwrap().recv().unwrap();
        crate::files::ops::rename(&from, wanted)
    });
    name.text = "note.txt".to_owned();
    pad.harness.state_mut().open_app(EmbeddedApp::Name(name));
    pad.harness.run_steps(2);
    for button in [Right, Right, Right, Right, Right, Right, Right, A] {
        for pressed in [true, false] {
            pad.buttons.send(PadEvent { button, pressed }).unwrap();
            pad.harness.run_steps(2);
        }
    }
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Name(name)) if name.busy()));
    release.send(()).unwrap();
    pad.settle();
    assert!(pad.app().app().is_none());
    assert_eq!(pad.selected_name(), "renamed.txt");
    assert_eq!(
        pad.notice().as_deref(),
        Some("Renamed note.txt to renamed.txt")
    );
}
