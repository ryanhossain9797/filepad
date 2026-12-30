use super::*;

fn files(home: &Path) {
    folders(home);
    fs::write(home.join("b.txt"), "b").unwrap();
    fs::write(home.join("c.txt"), "c").unwrap();
}

fn highlight(pad: &mut Pad, name: &str) {
    let app = pad.app();
    let entry = app
        .browser
        .entries()
        .iter()
        .position(|e| e.name == name)
        .expect("the entry is listed");
    let index = app.tile_of_entry(entry);
    let state = pad.harness.state_mut();
    state.focus = Focus::Grid;
    state.select(index);
    pad.harness.run_steps(2);
}

fn targets(pad: &Pad) -> Vec<String> {
    let menu = pad.item_menu().expect("the item popup is open");
    menu.targets
        .iter()
        .map(|path| path.file_name().unwrap().to_string_lossy().into_owned())
        .collect()
}

fn resolved(pad: &Pad) -> Vec<String> {
    let app = pad.app();
    let menu = pad.item_menu().expect("the item popup is open");
    let listed = app.browser.entries();
    app.menu_entries(&menu.targets)
        .iter()
        .map(|i| listed[*i].name.clone())
        .collect()
}

fn summary(pad: &Pad) -> String {
    let app = pad.app();
    let menu = pad.item_menu().expect("the item popup is open");
    let listed = app.browser.entries();
    let found = app.menu_entries(&menu.targets);
    assert_eq!(found.len(), menu.targets.len());
    crate::files::entries::summary(found.iter().map(|i| &listed[*i]))
}

fn rename_text(pad: &Pad) -> String {
    match pad.app().app() {
        Some(EmbeddedApp::Name(name)) => name.text.clone(),
        _ => panic!("the Name app didn't open"),
    }
}

#[test]
fn a_refresh_that_reorders_the_grid_keeps_the_popup_on_its_target() {
    let mut pad = Pad::new(files);
    highlight(&mut pad, "c.txt");
    pad.press(Start);
    fs::write(pad.path("a.txt"), "a").unwrap();
    fs::write(pad.path("bb.txt"), "bb").unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert_eq!(targets(&pad), ["c.txt"]);
    assert_eq!(resolved(&pad), ["c.txt"]);
    pad.pick("Rename");
    pad.press(A);
    assert_eq!(rename_text(&pad), "c.txt");
}

#[test]
fn the_popup_keeps_its_target_when_the_highlight_moves_under_it() {
    let mut pad = Pad::new(files);
    highlight(&mut pad, "c.txt");
    pad.press(Start);
    highlight(&mut pad, "b.txt");
    assert_eq!(targets(&pad), ["c.txt"]);
    assert_eq!(resolved(&pad), ["c.txt"]);
    pad.pick("Rename");
    pad.press(A);
    assert_eq!(rename_text(&pad), "c.txt");
}

#[test]
fn removing_the_target_closes_the_popup() {
    let mut pad = Pad::new(files);
    highlight(&mut pad, "c.txt");
    pad.press(Start);
    fs::remove_file(pad.path("c.txt")).unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert!(pad.item_popup().is_none());
}

#[test]
fn a_group_popup_summarises_its_targets_and_closes_when_one_goes() {
    let mut pad = Pad::new(files);
    pad.go_to_action(Action::Select);
    pad.press(A);
    highlight(&mut pad, "beta");
    pad.press(A);
    highlight(&mut pad, "c.txt");
    pad.press(A);
    pad.press(Start);
    assert_eq!(targets(&pad), ["beta", "c.txt"]);
    assert_eq!(summary(&pad), "1 folder, 1 file");
    fs::write(pad.path("a.txt"), "a").unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert_eq!(summary(&pad), "1 folder, 1 file");
    fs::remove_file(pad.path("c.txt")).unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert!(pad.item_popup().is_none());
}

#[test]
fn a_refresh_keeps_the_ticks_that_survive_and_drops_the_rest() {
    let mut pad = Pad::new(files);
    pad.go_to_action(Action::Select);
    pad.press(A);
    highlight(&mut pad, "b.txt");
    pad.press(A);
    highlight(&mut pad, "c.txt");
    pad.press(A);
    fs::remove_file(pad.path("b.txt")).unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert!(pad.app().select_mode);
    let ticked: Vec<&PathBuf> = pad.app().selected.iter().collect();
    assert_eq!(ticked, [&pad.path("c.txt")]);
}

fn staged_names(pad: &Pad) -> Vec<String> {
    pad.app()
        .staged
        .as_ref()
        .map(|staged| staged.items.iter().map(|e| e.name.clone()).collect())
        .unwrap_or_default()
}

#[test]
fn confirming_a_popup_whose_target_just_went_does_nothing_but_close_it() {
    let mut pad = Pad::new(files);
    highlight(&mut pad, "alpha");
    pad.press(Start);
    pad.pick("Copy");
    pad.press(A);
    assert_eq!(staged_names(&pad), ["alpha"]);
    highlight(&mut pad, "beta");
    pad.press(Start);
    pad.pick("Copy");
    fs::remove_dir(pad.path("beta")).unwrap();
    pad.harness.state_mut().reload();
    let ctx = pad.harness.ctx.clone();
    let deadline = Instant::now() + Duration::from_secs(10);
    while pad.app().browser.pending().is_some() {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for the listing"
        );
        std::thread::sleep(Duration::from_millis(10));
        pad.harness.state_mut().poll_listing(&ctx);
    }
    assert!(pad.item_popup().is_some());
    for pressed in [true, false] {
        pad.buttons.send(PadEvent { button: A, pressed }).unwrap();
        pad.harness.step();
    }
    assert!(pad.item_popup().is_none());
    assert_eq!(staged_names(&pad), ["alpha"]);
}

const MP4: &[u8] = b"\0\0\0\x18ftypisom\0\0\x02\0isomiso2";

struct Held {
    outside: tempfile::TempDir,
}

impl Held {
    fn fifo(&self) -> PathBuf {
        self.outside.path().join("real")
    }

    fn release(&self) {
        let fifo = self.fifo();
        std::thread::spawn(move || {
            let mut writer = fs::OpenOptions::new().write(true).open(fifo).unwrap();
            std::io::Write::write_all(&mut writer, MP4).unwrap();
        })
        .join()
        .unwrap();
    }
}

fn held_blob() -> (Pad, Held) {
    let held = Held {
        outside: tempfile::tempdir().unwrap(),
    };
    let real = held.fifo();
    fs::write(&real, MP4).unwrap();
    let pad = Pad::new(|home| {
        std::os::unix::fs::symlink(&real, home.join("blob")).unwrap();
        fs::write(home.join("note.txt"), "hello").unwrap();
    });
    let blob = pad
        .app()
        .browser
        .entries()
        .iter()
        .find(|e| e.name == "blob");
    assert!(
        blob.is_some_and(|e| e.sniff),
        "blob isn't read for its contents"
    );
    fs::remove_file(&real).unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(&real)
        .status()
        .unwrap();
    assert!(made.success());
    (pad, held)
}

fn tap(pad: &mut Pad, button: PadButton) {
    send(pad, button, true);
    send(pad, button, false);
}

fn reading(pad: &Pad) -> bool {
    matches!(pad.app().screen, Screen::Browser(Overlay::Working(_)))
}

fn wait_for(wakes: &std::sync::atomic::AtomicUsize, count: usize) {
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while wakes.load(std::sync::atomic::Ordering::SeqCst) < count {
        assert!(
            std::time::Instant::now() < deadline,
            "the abandoned job never delivered"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn known_types_open_the_popup_in_the_same_frame() {
    let mut pad = Pad::new(files);
    highlight(&mut pad, "b.txt");
    send(&mut pad, Start, true);
    let menu = pad.item_menu().expect("the item popup is open");
    assert!(menu.popup.enabled_labels().contains(&"Edit"));
}

#[test]
fn a_nameless_file_is_read_off_the_ui_thread_and_input_stays_live() {
    let (mut pad, held) = held_blob();
    highlight(&mut pad, "blob");
    let tile = pad.app().grid_sel;
    tap(&mut pad, Start);
    assert!(reading(&pad));
    tap(&mut pad, Down);
    tap(&mut pad, A);
    assert!(reading(&pad));
    assert_eq!(pad.app().grid_sel, tile);
    pad.until(
        "the reading card",
        |app| matches!(&app.screen, Screen::Browser(Overlay::Working(working)) if working.shown()),
    );
    pad.harness.run_steps(2);
    assert!(
        pad.harness
            .query_by_label("Reading the file…    B  Close")
            .is_some()
    );
    held.release();
    pad.until("the read", |app| {
        !matches!(&app.screen, Screen::Browser(Overlay::Working(_)))
    });
    let popup = pad.item_popup().expect("the item popup is open");
    assert_eq!(popup.selected_label(), "Play");
    assert!(popup.enabled_labels().contains(&"Play"));
    assert!(pad.app().app().is_none());
}

#[test]
fn closing_the_popup_while_reading_discards_the_result() {
    let (mut pad, held) = held_blob();
    highlight(&mut pad, "blob");
    let (tile, focus) = (pad.app().grid_sel, pad.app().focus);
    let wakes = pad.count_wakes();
    tap(&mut pad, Start);
    assert!(reading(&pad));
    tap(&mut pad, B);
    assert!(matches!(pad.app().screen, Screen::Browser(Overlay::None)));
    held.release();
    wait_for(&wakes, 1);
    pad.harness.run_steps(2);
    assert!(matches!(pad.app().screen, Screen::Browser(Overlay::None)));
    assert_eq!(pad.notice(), None);
    assert_eq!((pad.app().grid_sel, pad.app().focus), (tile, focus));
}

#[test]
fn switching_files_while_reading_never_applies_the_old_files_facts() {
    let (mut pad, held) = held_blob();
    highlight(&mut pad, "blob");
    let wakes = pad.count_wakes();
    tap(&mut pad, Start);
    assert!(reading(&pad));
    tap(&mut pad, B);
    highlight(&mut pad, "note.txt");
    tap(&mut pad, Start);
    assert!(!reading(&pad));
    held.release();
    wait_for(&wakes, 1);
    pad.harness.run_steps(2);
    assert_eq!(targets(&pad), ["note.txt"]);
    assert!(!pad.item_popup().unwrap().enabled_labels().contains(&"Play"));
}

fn name_app(pad: &mut Pad, text: &str) {
    let Some(EmbeddedApp::Name(name)) = pad.harness.state_mut().app_mut() else {
        panic!("the Name app didn't open");
    };
    name.text = text.to_owned();
    pad.presses(&[Right; 7]);
    pad.press(A);
}

fn name_error(pad: &Pad) -> Option<String> {
    match pad.app().app() {
        Some(EmbeddedApp::Name(name)) => name.error.clone(),
        _ => panic!("the Name app closed"),
    }
}

#[test]
fn rename_takes_the_new_name_on_the_worker_and_a_taken_one_is_refused_in_place() {
    let mut pad = Pad::new(files);
    highlight(&mut pad, "c.txt");
    pad.press(Start);
    pad.pick("Rename");
    pad.press(A);
    name_app(&mut pad, "b.txt");
    assert!(name_error(&pad).is_some());
    assert!(pad.path("c.txt").is_file());
    name_app(&mut pad, "d.txt");
    assert!(pad.app().app().is_none());
    assert!(pad.path("d.txt").is_file() && !pad.path("c.txt").exists());
    assert_eq!(pad.selected_name(), "d.txt");
    assert_eq!(pad.notice().as_deref(), Some("Renamed c.txt to d.txt"));
}

#[test]
fn compress_checks_the_name_on_the_worker_then_writes_the_zip_in_the_mover() {
    let mut pad = Pad::new(|home| {
        files(home);
        fs::write(home.join("taken.zip"), "not a zip").unwrap();
    });
    highlight(&mut pad, "c.txt");
    pad.press(Start);
    pad.pick("Compress");
    pad.press(A);
    name_app(&mut pad, "taken.zip");
    assert!(name_error(&pad).is_some());
    assert_eq!(fs::read(pad.path("taken.zip")).unwrap(), b"not a zip");
    name_app(&mut pad, "c.zip");
    pad.until("the Mover to finish", |app| app.app().is_none());
    let zip = fs::read(pad.path("c.zip")).unwrap();
    assert!(zip.starts_with(b"PK"));
}

#[test]
fn a_press_in_the_frame_a_read_lands_goes_to_the_card_not_the_popup_it_opens() {
    let (mut pad, held) = held_blob();
    highlight(&mut pad, "blob");
    let wakes = pad.count_wakes();
    tap(&mut pad, Start);
    assert!(reading(&pad));
    held.release();
    wait_for(&wakes, 1);
    send(&mut pad, A, true);
    send(&mut pad, A, false);
    let popup = pad.item_popup().expect("the read opened the item popup");
    assert_eq!(popup.selected_label(), "Play");
    assert!(pad.app().app().is_none());
    assert_eq!(pad.notice(), None);
}

#[test]
fn copy_and_paste_through_the_popup_and_the_clipboard_tile() {
    let mut pad = Pad::new(folders);
    pad.presses(&[A, Start, Right, A]);
    assert!(pad.app().staged.is_some());
    assert!(pad.item_popup().is_none());

    pad.presses(&[B, Right, A]);
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    pad.presses(&[Right, Right, Right, A]);
    assert!(pad.stage_popup_open());
    pad.press(A);
    pad.until("the paste job", |app| {
        app.app().is_none() && app.notice.is_some()
    });
    assert_eq!(
        fs::read_to_string(pad.path("beta/note.txt")).unwrap(),
        "hello\n"
    );
    assert!(pad.path("alpha/note.txt").exists());
}

#[test]
fn delete_asks_first_and_cancel_keeps_the_folder() {
    let mut pad = Pad::new(folders);
    pad.press(Start);
    pad.pick("Delete");
    pad.press(A);
    assert!(pad.item_popup().is_some());
    assert!(
        pad.harness
            .query_by_label("A  Confirm    B  Back")
            .is_some()
    );
    pad.press(A);
    assert!(pad.item_popup().is_some());
    assert!(
        pad.harness
            .query_by_label("A  Select    B  Close")
            .is_some()
    );
    pad.press(B);
    assert!(pad.item_popup().is_none());
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert!(pad.path("alpha").exists());

    pad.press(Start);
    pad.pick("Delete");
    pad.presses(&[A, Right, A]);
    pad.until("the delete job", |app| {
        app.app().is_none() && app.notice.is_some()
    });
    pad.settle();
    assert!(!pad.path("alpha").exists());
    assert_eq!(pad.notice().as_deref(), Some("Deleted alpha"));
    assert_eq!(pad.selected_name(), "beta");
}

#[test]
fn paste_with_rename_duplicates_a_copy_in_its_own_folder() {
    let mut pad = Pad::new(folders);
    pad.presses(&[A, Start, Right, A]);
    assert!(pad.app().staged.is_some());
    pad.presses(&[Up, Right, Right, Right, Right, A]);
    assert!(pad.stage_popup_open());
    pad.presses(&[Right, Right, A]);
    pad.until("the paste job", |app| {
        app.app().is_none() && app.notice.is_some()
    });
    assert!(pad.notice().is_some_and(|n| n.contains("as note (2).txt")));
    assert_eq!(
        fs::read_to_string(pad.path("alpha/note (2).txt")).unwrap(),
        "hello\n"
    );
}

#[test]
fn a_on_a_file_opens_the_same_menu_as_start() {
    let mut pad = Pad::new(one_file("notes.txt"));
    pad.press(A);
    let targets = pad.item_menu().unwrap().targets.clone();
    assert_eq!(targets, [pad.path("notes.txt")]);
    assert!(pad.app().app().is_none());
    pad.press(B);
    pad.press(Start);
    assert_eq!(pad.item_menu().unwrap().targets, targets);
    pad.press(B);
    pad.harness.get_by_label("notes.txt").click();
    pad.harness.run_steps(3);
    pad.settle();
    assert!(pad.item_popup().is_none());
}

#[test]
fn incomplete_menu_rows_align_left_and_navigation_follows_the_visible_columns() {
    let mut pad = Pad::new(one_file("notes.txt"));
    pad.press(A);
    pad.harness.run_steps(5);
    pad.settle();
    let labels = pad.item_popup().unwrap().labels();
    let popup_left = pad.harness.get_by_label(labels[0]).rect().left() - 1.0;
    let rect = |pad: &Pad, label: &str| {
        pad.harness
            .get_all_by_label(label)
            .map(|node| node.rect())
            .find(|rect| rect.left() >= popup_left)
            .unwrap()
    };
    let first = rect(&pad, labels[0]);
    let cols = labels
        .iter()
        .take_while(|l| (rect(&pad, l).top() - first.top()).abs() < 1.0)
        .count();
    assert!(
        cols >= 3 && !labels.len().is_multiple_of(cols),
        "{cols} columns"
    );
    let last_row = rect(&pad, labels[labels.len() / cols * cols]);
    assert!((last_row.left() - first.left()).abs() < 1.0);
    pad.pick("Copy");
    pad.press(Down);
    let below = pad.item_popup().unwrap().selected_label();
    assert!((rect(&pad, below).left() - rect(&pad, "Copy").left()).abs() < 1.0);
    assert!(rect(&pad, below).top() > rect(&pad, "Copy").top());
    pad.press(Up);
    assert_eq!(pad.item_popup().unwrap().selected_label(), "Copy");
}

#[rstest]
#[case::at_100_percent(100, 4)]
#[case::at_120_percent(120, 5)]
fn the_item_popup_adds_columns_instead_of_scrolling(#[case] zoom: u16, #[case] cols: usize) {
    let mut pad = Pad::new(move |home| {
        fs::write(home.join("notes.txt"), "hello").unwrap();
        let config = home.join(".config/filepad");
        fs::create_dir_all(&config).unwrap();
        fs::write(
            config.join("settings.toml"),
            format!("show_hidden = false\n[displays]\n'Unknown display-1280x800' = {zoom}\n"),
        )
        .unwrap();
    });
    assert_eq!(pad.app().scale.percent(), zoom);
    assert_eq!(pad.selected_name(), "notes.txt");
    pad.press(A);
    pad.harness.run_steps(5);
    pad.settle();
    let screen = pad.harness.ctx.content_rect();
    let hint = pad.harness.get_by_label("A  Select    B  Close").rect();
    assert!(screen.contains_rect(hint));
    for label in pad.item_popup().unwrap().labels() {
        let nodes: Vec<_> = pad.harness.query_all_by_label(label).collect();
        assert!(!nodes.is_empty(), "{label} isn't drawn");
        for node in nodes {
            let tile = node.rect();
            assert!(
                screen.contains_rect(tile),
                "{label} is off screen: {tile:?}"
            );
            assert!(
                tile.bottom() <= hint.top(),
                "{label} {tile:?} reaches the hint {hint:?}"
            );
        }
    }
    let labels = pad.item_popup().unwrap().labels();
    let top = |label: &str| {
        pad.harness
            .query_all_by_label(label)
            .last()
            .unwrap()
            .rect()
            .top()
    };
    let first_row = labels
        .iter()
        .take_while(|l| (top(l) - top(labels[0])).abs() < 1.0);
    assert_eq!(first_row.count(), cols);
}

#[test]
fn the_menu_goes_by_name_and_reads_a_file_only_when_its_name_says_nothing() {
    let mut pad = Pad::new(|home| {
        let mut zip = zip::ZipWriter::new(fs::File::create(home.join("backup")).unwrap());
        zip.start_file("notes/a.txt", zip::write::SimpleFileOptions::default())
            .unwrap();
        std::io::Write::write_all(&mut zip, b"hello").unwrap();
        zip.finish().unwrap();
        fs::write(home.join("photo.png"), "not a picture").unwrap();
    });
    assert_eq!(pad.selected_name(), "backup");
    pad.press(Start);
    let enabled = pad.item_popup().unwrap().enabled_labels();
    assert!(enabled.contains(&"Extract"), "{enabled:?}");
    assert!(!enabled.contains(&"Edit"), "{enabled:?}");
    pad.presses(&[B, Right, Start]);
    assert_eq!(pad.selected_name(), "photo.png");
    let enabled = pad.item_popup().unwrap().enabled_labels();
    assert!(enabled.contains(&"View"), "{enabled:?}");
    assert!(!enabled.contains(&"Edit"), "{enabled:?}");
}

#[test]
fn work_takes_no_presses_and_b_closes_it_dropping_its_late_result() {
    let mut pad = Pad::new(folders);
    let wakes = pad.count_wakes();
    let start = pad.app().grid_sel;
    let target = pad.path("alpha");
    let (release, gate) = mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let (stopped_tx, stopped) = mpsc::channel();
    pad.harness.state_mut().work(
        target.clone(),
        "alpha",
        "Working",
        || crate::app::working::Done::Nothing,
        move |stop| {
            gate.lock().unwrap().recv().unwrap();
            stopped_tx.send(stop.requested()).unwrap();
            crate::app::working::Done::Error("late".to_owned())
        },
    );
    let press = |pad: &mut Pad, button| {
        for pressed in [true, false] {
            pad.buttons.send(PadEvent { button, pressed }).unwrap();
            pad.harness.run_steps(2);
        }
    };
    press(&mut pad, A);
    press(&mut pad, Right);
    assert!(matches!(
        pad.app().screen,
        Screen::Browser(Overlay::Working(_))
    ));
    assert_eq!(pad.app().grid_sel, start);
    press(&mut pad, B);
    assert!(matches!(pad.app().screen, Screen::Browser(Overlay::None)));
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    pad.harness.state_mut().work(
        target,
        "alpha",
        "Working",
        || crate::app::working::Done::Nothing,
        |_| crate::app::working::Done::Error("landed".to_owned()),
    );
    pad.settle();
    assert_eq!(pad.notice().as_deref(), Some("landed"));
    release.send(()).unwrap();
    assert!(stopped.recv_timeout(Duration::from_secs(10)).unwrap());
    pad.until("the abandoned job to deliver", |_| {
        wakes.load(std::sync::atomic::Ordering::SeqCst) >= 2
    });
    assert_eq!(pad.notice().as_deref(), Some("landed"));
}

#[test]
fn a_worker_that_crashes_reading_a_file_opens_the_menu_from_its_name() {
    let mut pad = Pad::new(|home| fs::write(home.join("notes.txt"), "x").unwrap());
    let entry = pad
        .app()
        .browser
        .entries()
        .iter()
        .find(|entry| entry.name == "notes.txt")
        .unwrap()
        .clone();
    let named = crate::files::facts::Facts::from_name(&entry);
    let targets = vec![entry.path.clone()];
    pad.harness.state_mut().work(
        entry.path.clone(),
        "notes.txt",
        "Reading the file",
        move || crate::app::working::Done::Menu {
            targets,
            facts: named,
            context: crate::app::item_menu::Context { steam: false },
        },
        |_| panic!("reading crashed"),
    );
    pad.settle();
    assert_eq!(pad.item_menu().unwrap().targets, [pad.path("notes.txt")]);
    assert!(pad.item_popup().unwrap().enabled_labels().contains(&"Edit"));
}
