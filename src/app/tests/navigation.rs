use super::*;

#[test]
fn a_refresh_that_lands_after_a_move_keeps_the_move() {
    let mut pad = Pad::new(folders);
    assert_eq!(pad.selected_name(), "alpha");
    let beta = pad.app().grid_sel + 1;
    pad.harness.state_mut().reload();
    pad.harness.state_mut().select(beta);
    pad.settle();
    assert_eq!(pad.selected_name(), "beta");
}

#[test]
fn starts_in_home_on_the_first_item() {
    let pad = Pad::new(folders);
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert_eq!(pad.app().focus, Focus::Grid);
    assert_eq!(pad.selected_name(), "alpha");
    let version = concat!("Filepad ", env!("CARGO_PKG_VERSION"));
    assert!(pad.harness.query_by_label(version).is_some());
}

#[test]
fn a_opens_a_folder_and_b_comes_back_to_it() {
    let mut pad = Pad::new(folders);
    pad.press(Right);
    assert_eq!(pad.selected_name(), "beta");
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    pad.press(B);
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert_eq!(pad.selected_name(), "beta");
}

#[test]
fn select_mode_ticks_items_and_b_leaves_it() {
    let mut pad = Pad::new(folders);
    pad.go_to_action(Action::Select);
    pad.press(A);
    assert!(pad.app().select_mode);
    assert!(pad.harness.query_by_label("0 selected").is_some());
    pad.go_to_first_entry();
    pad.presses(&[A, Right, A]);
    assert!(pad.harness.query_by_label("2 selected").is_some());
    assert_eq!(pad.app().selected.len(), 2);
    pad.press(B);
    assert!(!pad.app().select_mode);
    assert!(pad.app().selected.is_empty());
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
}

#[test]
fn start_on_an_action_tile_opens_nothing_and_a_runs_it_even_in_select_mode() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right]);
    assert_eq!(pad.selected_name(), "");
    pad.press(Start);
    assert!(pad.item_popup().is_none());
    pad.go_to_action(Action::Select);
    pad.press(A);
    assert!(pad.app().select_mode);
    pad.go_to_first_entry();
    pad.press(A);
    assert_eq!(pad.app().selected.len(), 1);
    pad.presses(&[Up, Right, Right, A]);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Name(_))));
    assert!(!pad.app().select_mode);
    assert!(pad.app().selected.is_empty());
}

#[test]
fn the_clipboard_tile_does_nothing_until_something_is_staged() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, Right, Right, Right, A]);
    assert!(!pad.stage_popup_open());
    assert!(pad.notice().is_some_and(|n| n.contains("Nothing to paste")));
}

#[test]
fn hidden_files_can_be_hidden_and_the_choice_is_saved() {
    let mut pad = Pad::new(|home| {
        folders(home);
        fs::write(home.join(".dotfile"), "").unwrap();
    });
    let dotfile = |pad: &Pad| {
        pad.app()
            .browser
            .entries()
            .iter()
            .any(|e| e.name == ".dotfile")
    };
    assert!(dotfile(&pad));
    let home = pad.home.path().to_path_buf();
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.go_to_action(Action::Hidden);
    pad.press(A);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
    let saved = fs::read_to_string(pad.path(".config/filepad/settings.toml")).unwrap();
    assert!(saved.contains("show_hidden = false"));
    pad.harness.state_mut().open(home.clone(), None);
    pad.settle();
    assert!(!dotfile(&pad));
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.go_to_action(Action::Hidden);
    pad.press(A);
    pad.harness.state_mut().open(home, None);
    pad.settle();
    assert!(dotfile(&pad));
}

#[test]
fn a_refresh_keeps_the_highlight_on_the_same_file() {
    let mut pad = Pad::new(|home| {
        fs::write(home.join("y.txt"), "").unwrap();
        fs::write(home.join("z.txt"), "").unwrap();
    });
    pad.press(Right);
    assert_eq!(pad.selected_name(), "z.txt");
    fs::write(pad.path("a.txt"), "").unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert_eq!(pad.selected_name(), "z.txt");
}

#[test]
fn a_refresh_after_the_highlighted_file_goes_keeps_the_position() {
    let mut pad = Pad::new(|home| {
        for name in ["a.txt", "b.txt", "c.txt"] {
            fs::write(home.join(name), "").unwrap();
        }
    });
    pad.press(Right);
    assert_eq!(pad.selected_name(), "b.txt");
    fs::remove_file(pad.path("b.txt")).unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert_eq!(pad.selected_name(), "c.txt");
}

#[test]
fn a_refresh_after_this_folder_is_gone_goes_up_to_one_that_exists() {
    let mut pad = Pad::new(folders);
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("alpha"));
    fs::remove_dir_all(pad.path("alpha")).unwrap();
    pad.harness.state_mut().show_info("Deleted alpha");
    pad.harness.state_mut().reload();
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert_eq!(pad.notice().as_deref(), Some("Deleted alpha"));
    assert!(
        pad.app()
            .browser
            .entries()
            .iter()
            .all(|e| e.name != "alpha")
    );
}

#[test]
fn a_file_made_outside_filepad_appears_and_the_selection_stays() {
    let mut pad = Pad::new(folders);
    pad.press(Right);
    assert_eq!(pad.selected_name(), "beta");
    fs::write(pad.path("aardvark.txt"), "made elsewhere").unwrap();
    pad.until("the folder to refresh", |app| {
        app.browser
            .entries()
            .iter()
            .any(|e| e.name == "aardvark.txt")
    });
    assert_eq!(pad.selected_name(), "beta");
}

#[test]
fn settings_ignore_start_and_folder_changes() {
    let mut pad = Pad::new(folders);
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.press(Start);
    assert!(pad.item_popup().is_none());
    fs::write(pad.path("new.txt"), "").unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
    assert!(pad.app().browser.entries().is_empty());
    assert!(pad.app().browser.pending().is_none());
    assert_eq!(pad.app().tile_count(), 6);
}

#[test]
fn a_slow_folder_keeps_the_old_one_then_shows_a_spinner_in_both_bars_together() {
    let mut pad = Pad::new(folders);
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, slow_listing);
    let alpha = pad.path("alpha");
    for pressed in [true, false] {
        pad.buttons.send(PadEvent { button: A, pressed }).unwrap();
        pad.harness.run_steps(2);
    }
    assert_eq!(pad.app().shown_path(), pad.home.path());
    assert!(pad.harness.query_by_label("beta").is_some());
    assert_eq!(pad.app().browser.cwd(), pad.home.path());

    std::thread::sleep(Duration::from_millis(200));
    pad.harness.run_steps(2);
    assert_eq!(pad.app().shown_path(), alpha);
    assert_eq!(pad.app().highlighted().0, "Loading…");
    assert!(pad.harness.query_by_label("beta").is_none());

    pad.settle();
    assert_eq!(pad.app().browser.cwd(), alpha);
    assert!(pad.harness.query_by_label("note.txt").is_some());
    assert_eq!(pad.app().shown_path(), alpha);
}

#[test]
fn presses_queued_while_a_folder_opens_never_reach_the_folder_left_behind() {
    let mut pad = Pad::new(|home| {
        folders(home);
        fs::write(home.join("beta/note.txt"), "beta's own\n").unwrap();
    });
    pad.presses(&[A, Start, Right, A]);
    assert!(pad.app().staged.is_some());
    pad.presses(&[B, Right]);
    assert_eq!(pad.selected_name(), "beta");
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, slow_listing);
    for button in [A, Up, Right, Right, Right, A] {
        for pressed in [true, false] {
            pad.buttons.send(PadEvent { button, pressed }).unwrap();
        }
    }
    pad.harness.step();
    assert!(!pad.stage_popup_open());
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    assert!(!pad.stage_popup_open());
    pad.press(A);
    std::thread::sleep(Duration::from_millis(300));
    pad.harness.run_steps(4);
    assert_eq!(
        fs::read_to_string(pad.path("beta/note.txt")).unwrap(),
        "beta's own\n"
    );
}

#[test]
fn a_click_on_the_folder_left_behind_does_nothing_while_another_opens() {
    let mut pad = Pad::new(folders);
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, slow_listing);
    pad.harness
        .state_mut()
        .open(pad.home.path().join("beta"), None);
    pad.harness.step();
    pad.harness.get_by_label("alpha").click();
    pad.harness.run_steps(2);
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
}

#[test]
fn a_click_pressed_in_one_folder_and_released_in_the_next_does_nothing() {
    let mut pad = Pad::at_60_fps(|home| {
        folders(home);
        fs::write(home.join("beta/note.txt"), "original").unwrap();
    });
    pad.presses(&[A, Start, Right, A]);
    pad.presses(&[B, Right]);
    assert_eq!(pad.selected_name(), "beta");
    let at = pad.harness.get_by_label("Paste…").rect().center();
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    pad.harness
        .input_mut()
        .events
        .push(egui::Event::PointerMoved(at));
    pad.harness.input_mut().events.push(button(true));
    pad.harness.step();
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    assert!(!pad.stage_popup_open());
    pad.harness.input_mut().events.push(button(false));
    pad.harness.step();
    assert!(!pad.stage_popup_open());
    pad.harness.run_steps(30);
    pad.harness.get_by_label("Paste…").click();
    pad.harness.run_steps(2);
    assert!(pad.stage_popup_open());
}

#[rstest]
#[case::before_the_spinner(0)]
#[case::with_the_spinner(200)]
fn back_while_a_folder_loads_goes_up_from_the_folder_being_loaded(#[case] wait: u64) {
    let mut pad = Pad::new(folders);
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("alpha"));
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, slow_listing);
    pad.harness
        .state_mut()
        .open(pad.home.path().join("beta"), None);
    std::thread::sleep(Duration::from_millis(wait));
    pad.harness.run_steps(2);
    assert!(pad.app().opening());
    pad.press(B);
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert_eq!(pad.selected_name(), "beta");
}

#[derive(Clone, Copy, Debug)]
enum Before {
    Nothing,
    Opening,
    Refreshing,
    Selecting,
    Popup,
    Mover,
}

#[derive(Clone, Copy, Debug)]
enum Gesture {
    Press,
    Click,
    Start,
    RightClick,
}

fn click_at(pad: &mut Pad, at: egui::Pos2, button: egui::PointerButton) {
    let event = |pressed| egui::Event::PointerButton {
        pos: at,
        button,
        pressed,
        modifiers: egui::Modifiers::default(),
    };
    pad.harness
        .input_mut()
        .events
        .push(egui::Event::PointerMoved(at));
    pad.harness.step();
    pad.harness.input_mut().events.push(event(true));
    pad.harness.step();
    pad.harness.input_mut().events.push(event(false));
    pad.harness.step();
}

fn on_alpha(before: Before, gesture: Gesture) -> (Pad, mpsc::Sender<()>) {
    let mut pad = Pad::new(|home| {
        folders(home);
        let made = std::process::Command::new("mkfifo")
            .arg(home.join("slow.tar"))
            .status()
            .unwrap();
        assert!(made.success());
    });
    assert_eq!(pad.selected_name(), "alpha");
    let at = pad.harness.get_by_label("alpha").rect().center();
    let (release, gate) = mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let slow = match before {
        Before::Opening => Some(pad.path("beta")),
        Before::Refreshing => Some(pad.home.path().to_path_buf()),
        _ => None,
    };
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, move |dir| {
        if slow.as_deref() == Some(dir) {
            let _ = gate.lock().unwrap().recv();
        }
        crate::files::entries::load_dir(dir)
    });
    let state = pad.harness.state_mut();
    match before {
        Before::Nothing => {}
        Before::Opening => state.open(pad.home.path().join("beta"), None),
        Before::Refreshing => state.reload(),
        Before::Selecting => state.select_mode = true,
        Before::Popup => state.open_popup(),
        Before::Mover => state.start(crate::files::operation::Operation::Extract {
            archives: vec![pad.home.path().join("slow.tar")],
            into: pad.home.path().to_path_buf(),
            conflict: crate::files::ops::Conflict::Fail,
        }),
    }
    pad.harness.step();
    match gesture {
        Gesture::Press | Gesture::Start => {
            let button = if let Gesture::Press = gesture {
                A
            } else {
                Start
            };
            send(&mut pad, button, true);
            send(&mut pad, button, false);
        }
        Gesture::Click => click_at(&mut pad, at, egui::PointerButton::Primary),
        Gesture::RightClick => click_at(&mut pad, at, egui::PointerButton::Secondary),
    }
    (pad, release)
}

fn let_go(pad: &mut Pad, before: Before, release: mpsc::Sender<()>) {
    drop(release);
    if let Before::Mover = before {
        drop(
            fs::OpenOptions::new()
                .write(true)
                .open(pad.path("slow.tar")),
        );
    }
    pad.settle();
    if let Before::Opening = before {
        assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    }
}

#[rstest]
#[case::idle_press(Before::Nothing, Gesture::Press, true)]
#[case::idle_click(Before::Nothing, Gesture::Click, true)]
#[case::opening_press(Before::Opening, Gesture::Press, false)]
#[case::opening_click(Before::Opening, Gesture::Click, false)]
#[case::refreshing_press(Before::Refreshing, Gesture::Press, true)]
#[case::refreshing_click(Before::Refreshing, Gesture::Click, true)]
#[case::selecting_press(Before::Selecting, Gesture::Press, false)]
#[case::selecting_click(Before::Selecting, Gesture::Click, false)]
#[case::popup_press(Before::Popup, Gesture::Press, false)]
#[case::popup_click(Before::Popup, Gesture::Click, false)]
#[case::mover_press(Before::Mover, Gesture::Press, false)]
#[case::mover_click(Before::Mover, Gesture::Click, false)]
fn a_press_and_a_click_on_a_folder_open_it_in_the_same_states(
    #[case] before: Before,
    #[case] gesture: Gesture,
    #[case] opens: bool,
) {
    let (mut pad, release) = on_alpha(before, gesture);
    let ticked = pad.app().selected.contains(&pad.path("alpha"));
    assert_eq!(ticked, matches!(before, Before::Selecting));
    let_go(&mut pad, before, release);
    assert_eq!(pad.app().browser.cwd() == pad.path("alpha"), opens);
}

#[rstest]
#[case::idle_start(Before::Nothing, Gesture::Start, true)]
#[case::idle_right_click(Before::Nothing, Gesture::RightClick, true)]
#[case::opening_start(Before::Opening, Gesture::Start, false)]
#[case::opening_right_click(Before::Opening, Gesture::RightClick, false)]
#[case::refreshing_start(Before::Refreshing, Gesture::Start, true)]
#[case::refreshing_right_click(Before::Refreshing, Gesture::RightClick, true)]
#[case::selecting_start(Before::Selecting, Gesture::Start, true)]
#[case::selecting_right_click(Before::Selecting, Gesture::RightClick, true)]
#[case::mover_start(Before::Mover, Gesture::Start, false)]
#[case::mover_right_click(Before::Mover, Gesture::RightClick, false)]
fn start_and_a_right_click_on_a_folder_open_its_popup_in_the_same_states(
    #[case] before: Before,
    #[case] gesture: Gesture,
    #[case] opens: bool,
) {
    let (mut pad, release) = on_alpha(before, gesture);
    let popup = match &pad.app().screen {
        Screen::Browser(Overlay::Item(menu)) => Some(menu.targets.clone()),
        _ => None,
    };
    assert_eq!(popup.is_some(), opens);
    if let Some(targets) = popup {
        assert_eq!(targets, [pad.path("alpha")]);
    }
    assert!(pad.app().selected.is_empty());
    let_go(&mut pad, before, release);
    assert_ne!(pad.app().browser.cwd(), pad.path("alpha"));
}

#[test]
fn moving_to_the_sidebar_while_a_folder_loads_keeps_the_sidebar() {
    let mut pad = Pad::new(folders);
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, slow_listing);
    pad.harness
        .state_mut()
        .open(pad.home.path().join("beta"), None);
    std::thread::sleep(Duration::from_millis(200));
    pad.harness.run_steps(2);
    assert!(pad.app().loading().is_some());
    pad.press(Left);
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    assert_eq!(pad.app().focus, Focus::Sidebar);
}

#[test]
fn the_old_folder_vanishing_doesnt_cancel_a_navigation_in_flight() {
    let mut pad = Pad::new(folders);
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("alpha"));
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, slow_listing);
    pad.harness
        .state_mut()
        .open(pad.home.path().join("beta"), None);
    fs::remove_dir_all(pad.path("alpha")).unwrap();
    pad.harness.state_mut().reload();
    pad.settle();
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
}

#[test]
fn diagnostics_is_a_folder_in_settings_with_the_log_and_back() {
    let mut pad = Pad::new(folders);
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.go_to_action(Action::Diagnostics);
    assert_eq!(pad.app().highlighted().0, "Diagnostics");
    pad.press(A);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Diagnostics)
    ));
    assert!(matches!(
        pad.app().tile(pad.app().grid_sel),
        Some(Tile::Action(Action::Log))
    ));
    assert!(pad.harness.query_by_label("back ../").is_some());
    assert_eq!(
        pad.app().highlighted().1,
        "Filepad couldn't write its log this time"
    );
    pad.press(A);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Diagnostics)
    ));
    pad.press(B);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
    assert!(matches!(
        pad.app().tile(pad.app().grid_sel),
        Some(Tile::Action(Action::Diagnostics))
    ));
    pad.press(A);
    pad.press(Left);
    assert_eq!(pad.app().grid_sel, 0);
    pad.press(A);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
    pad.press(B);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
}

#[test]
fn the_controller_is_ignored_while_another_window_has_focus() {
    let mut pad = Pad::new(folders);
    let start = pad.app().grid_sel;
    pad.harness.input_mut().focused = false;
    pad.presses(&[Right, Right, Start]);
    assert_eq!(pad.app().grid_sel, start);
    assert!(pad.item_popup().is_none());
    pad.harness.input_mut().focused = true;
    pad.press(Right);
    assert_eq!(pad.app().grid_sel, start + 1);
}

#[test]
fn a_direction_held_when_focus_goes_stops_repeating() {
    let mut pad = Pad::new(folders);
    let start = pad.app().grid_sel;
    pad.harness
        .state_mut()
        .input
        .pad(Right, true, Instant::now());
    pad.harness.input_mut().focused = false;
    pad.harness.run_steps(2);
    pad.harness.input_mut().focused = true;
    pad.harness.run_steps(2);
    std::thread::sleep(Duration::from_millis(600));
    pad.harness.run_steps(2);
    assert_eq!(pad.app().grid_sel, start);
}

#[test]
fn a_window_that_never_reports_focus_still_takes_the_controller() {
    let mut pad = Pad::new(folders);
    pad.harness.state_mut().input = crate::input::Mapper::default();
    pad.harness.input_mut().focused = false;
    let start = pad.app().grid_sel;
    pad.press(Right);
    assert_eq!(pad.app().grid_sel, start + 1);
}

type Listing = std::io::Result<Vec<crate::files::entries::Entry>>;

fn gated(
    folder: &'static str,
) -> (
    impl Fn(&Path) -> Listing + Send + Sync + 'static,
    mpsc::Receiver<()>,
    Sender<()>,
) {
    let (read, was_read) = mpsc::channel();
    let (release, gate) = mpsc::channel::<()>();
    let gate = std::sync::Mutex::new(gate);
    let list = move |dir: &Path| {
        let entries = crate::files::entries::load_dir(dir);
        if dir.ends_with(folder) {
            let _ = read.send(());
            let _ = gate.lock().unwrap().recv();
        }
        entries
    };
    (list, was_read, release)
}

#[test]
fn a_change_after_the_folder_is_read_but_before_it_shows_still_shows() {
    let mut pad = Pad::new(folders);
    let (list, read, release) = gated("alpha");
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, list);
    send(&mut pad, A, true);
    send(&mut pad, A, false);
    read.recv_timeout(Duration::from_secs(10)).unwrap();
    fs::write(pad.path("alpha/late.txt"), "late\n").unwrap();
    fs::write(pad.path("alpha/note.txt"), "hello, edited later\n").unwrap();
    release.send(()).unwrap();
    drop(release);
    pad.until("the late file and the edit to show", |app| {
        let entries = app.browser.entries();
        entries.iter().any(|e| e.name == "late.txt")
            && entries.iter().any(|e| e.name == "note.txt" && e.size == 20)
    });
    assert_eq!(pad.app().browser.cwd(), pad.path("alpha"));
}

#[test]
fn a_change_while_the_watch_is_still_elsewhere_shows_in_the_listing() {
    let mut pad = Pad::new(folders);
    let (list, read, release) = gated("beta");
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, list);
    pad.press(Right);
    assert_eq!(pad.selected_name(), "beta");
    send(&mut pad, A, true);
    send(&mut pad, A, false);
    read.recv_timeout(Duration::from_secs(10)).unwrap();
    send(&mut pad, B, true);
    send(&mut pad, B, false);
    fs::write(pad.path("late.txt"), "late\n").unwrap();
    release.send(()).unwrap();
    drop(release);
    let (home, beta) = (pad.home.path().to_path_buf(), pad.path("beta"));
    pad.until("home to show with the late file", |app| {
        assert_ne!(app.browser.cwd(), beta);
        app.browser.pending().is_none()
            && app.browser.cwd() == home
            && app.browser.entries().iter().any(|e| e.name == "late.txt")
    });
    assert_eq!(pad.selected_name(), "beta");
    fs::write(pad.path("later.txt"), "later\n").unwrap();
    pad.until("a later file to show", |app| {
        app.browser.entries().iter().any(|e| e.name == "later.txt")
    });
}

fn beta_fails(dir: &Path) -> std::io::Result<Vec<crate::files::entries::Entry>> {
    if dir.ends_with("beta") {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    crate::files::entries::load_dir(dir)
}

#[test]
fn a_folder_that_fails_to_open_leaves_the_shown_one_watched() {
    let mut pad = Pad::new(folders);
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, beta_fails);
    pad.presses(&[Right, A]);
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    fs::write(pad.path("late.txt"), "late\n").unwrap();
    pad.until("the new file to show", |app| {
        app.browser.entries().iter().any(|e| e.name == "late.txt")
    });
}

#[test]
fn a_folder_replaced_while_open_keeps_updating() {
    let mut pad = Pad::new(folders);
    pad.press(Right);
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("beta"));
    fs::rename(pad.path("beta"), pad.path("old")).unwrap();
    fs::create_dir(pad.path("beta")).unwrap();
    fs::write(pad.path("beta/one"), "1").unwrap();
    pad.until("the replacement's file to show", |app| {
        app.browser.entries().iter().any(|e| e.name == "one")
    });
    fs::write(pad.path("beta/two"), "2").unwrap();
    pad.until("a later file to show", |app| {
        app.browser.entries().iter().any(|e| e.name == "two")
    });
}

fn beta_fails_after_a_change(dir: &Path) -> std::io::Result<Vec<crate::files::entries::Entry>> {
    if dir.ends_with("beta") {
        fs::write(dir.parent().unwrap().join("during.txt"), "x").unwrap();
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    crate::files::entries::load_dir(dir)
}

#[test]
fn a_folder_that_fails_to_open_refreshes_the_one_still_shown() {
    let mut pad = Pad::new(folders);
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister =
        crate::files::listing::Lister::spawn_with(ctx, beta_fails_after_a_change);
    pad.presses(&[Right, A]);
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    pad.until("the file made meanwhile to show", |app| {
        app.browser.entries().iter().any(|e| e.name == "during.txt")
    });
    assert!(pad.notice().unwrap().starts_with("Can't open"));
}

fn home_fails(dir: &Path) -> std::io::Result<Vec<crate::files::entries::Entry>> {
    if !dir.ends_with("alpha") {
        return Err(std::io::ErrorKind::PermissionDenied.into());
    }
    crate::files::entries::load_dir(dir)
}

#[test]
fn a_gone_folder_whose_parent_cant_be_listed_doesnt_retry_forever() {
    let mut pad = Pad::new(folders);
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().lister = crate::files::listing::Lister::spawn_with(ctx, home_fails);
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("alpha"));
    fs::remove_dir_all(pad.path("alpha")).unwrap();
    let before = pad.app().browser.issued();
    pad.until("the refresh and the climb to fail", |app| {
        app.browser.issued() - before >= 2 && app.browser.pending().is_none()
    });
    assert_eq!(pad.app().browser.issued() - before, 2);
    assert!(pad.notice().is_some_and(|n| n.starts_with("Can't open")));
    pad.harness.run_steps(5);
    assert_eq!(pad.app().browser.issued() - before, 2);
    assert!(pad.app().browser.pending().is_none());
}
