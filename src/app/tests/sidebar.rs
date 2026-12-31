use super::*;
use crate::app::sidebar::SidebarRow;
use crate::files::uri;

fn with_sidebar(names: &'static [&'static str]) -> impl FnOnce(&Path) {
    move |home: &Path| {
        let mut uris = Vec::new();
        for name in names {
            fs::create_dir_all(home.join(name)).unwrap();
            uris.push(format!("{{ path = '{}' }}", uri::encode(&home.join(name))));
        }
        let config = home.join(".config/filepad");
        fs::create_dir_all(&config).unwrap();
        fs::write(
            config.join("settings.toml"),
            format!("sidebar_folders = [{}]\n", uris.join(", ")),
        )
        .unwrap();
    }
}

fn saved(pad: &Pad) -> Vec<PathBuf> {
    let (settings, problem) = Settings::load_from(pad.path(".config/filepad/settings.toml"));
    assert!(problem.is_none());
    settings
        .sidebar_folders()
        .iter()
        .map(|f| f.path.clone())
        .collect()
}

fn live(pad: &Pad) -> Vec<PathBuf> {
    pad.app().folders().iter().map(|f| f.path.clone()).collect()
}

fn row(pad: &Pad) -> SidebarRow {
    pad.app().sidebar_row(pad.app().sidebar_sel)
}

fn folder_popup(pad: &Pad) -> Option<usize> {
    match &pad.app().screen {
        Screen::Browser(Overlay::Folder { index, .. }) => Some(*index),
        _ => None,
    }
}

fn to_sidebar(pad: &mut Pad) {
    for _ in 0..8 {
        if pad.app().focus == Focus::Sidebar {
            return;
        }
        pad.press(Left);
    }
    panic!("Left never reached the sidebar");
}

fn to_first_folder(pad: &mut Pad) {
    to_sidebar(pad);
    while row(pad) != SidebarRow::Folder(0) {
        assert!(
            pad.app().sidebar_sel < pad.app().sidebar_rows(),
            "no folder row"
        );
        pad.press(Down);
    }
}

#[test]
fn add_to_sidebar_lists_the_folder_after_the_drives_and_saves_it() {
    let mut pad = Pad::new(folders);
    assert_eq!(pad.selected_name(), "alpha");
    pad.press(Start);
    assert_eq!(pad.item_popup().unwrap().selected_label(), "Add to sidebar");
    pad.press(A);
    assert_eq!(pad.notice().as_deref(), Some("Added alpha to the sidebar"));
    assert_eq!(
        saved(&pad),
        [pad.home.path().to_path_buf(), pad.path("alpha")]
    );
    let places = pad.app().places.len();
    assert_eq!(pad.app().sidebar_row(places + 1), SidebarRow::Folder(1));
    pad.press(Start);
    assert!(
        !pad.item_popup()
            .unwrap()
            .enabled_labels()
            .contains(&"Add to sidebar")
    );
}

#[test]
fn a_sidebar_folder_opens_with_a_and_start_removes_it() {
    let mut pad = Pad::new(with_sidebar(&["alpha", "beta"]));
    to_first_folder(&mut pad);
    assert_eq!(pad.app().sidebar_highlighted().0, "alpha");
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("alpha"));
    to_sidebar(&mut pad);
    assert_eq!(row(&pad), SidebarRow::Folder(0));
    pad.press(Start);
    assert_eq!(folder_popup(&pad), Some(0));
    pad.presses(&[Right, Right, A]);
    assert!(folder_popup(&pad).is_none());
    assert_eq!(
        pad.notice().as_deref(),
        Some("Removed alpha from the sidebar")
    );
    assert_eq!(saved(&pad), [pad.path("beta")]);
    assert_eq!(row(&pad), SidebarRow::Folder(0));
    assert_eq!(pad.app().sidebar_highlighted().0, "beta");
}

#[test]
fn a_missing_folder_stays_listed_and_says_why_it_cant_open() {
    let mut pad = Pad::new(with_sidebar(&["alpha"]));
    fs::remove_dir(pad.path("alpha")).unwrap();
    to_first_folder(&mut pad);
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.home.path());
    assert!(
        pad.notice().is_some_and(|n| n.contains("alpha")),
        "{:?}",
        pad.notice()
    );
    assert_eq!(row(&pad), SidebarRow::Folder(0));
}

#[test]
fn move_carries_the_folder_and_a_drops_it() {
    let mut pad = Pad::new(with_sidebar(&["alpha", "beta", "gamma"]));
    to_first_folder(&mut pad);
    pad.presses(&[Start, A]);
    assert!(pad.app().moving.is_some());
    pad.presses(&[Down, Down, Down]);
    assert_eq!(row(&pad), SidebarRow::Folder(2));
    assert_eq!(
        saved(&pad),
        [pad.path("alpha"), pad.path("beta"), pad.path("gamma")],
        "nothing is saved until it's dropped"
    );
    pad.press(A);
    assert!(pad.app().moving.is_none());
    assert_eq!(
        saved(&pad),
        [pad.path("beta"), pad.path("gamma"), pad.path("alpha")]
    );
    assert_eq!(pad.app().sidebar_highlighted().0, "alpha");
}

#[test]
fn b_puts_a_moved_folder_back() {
    let mut pad = Pad::new(with_sidebar(&["alpha", "beta"]));
    to_first_folder(&mut pad);
    pad.presses(&[Start, A, Down]);
    assert_eq!(live(&pad)[1], pad.path("alpha"));
    pad.press(B);
    assert!(pad.app().moving.is_none());
    assert_eq!(live(&pad), [pad.path("alpha"), pad.path("beta")]);
    assert_eq!(row(&pad), SidebarRow::Folder(0));
    assert_eq!(
        pad.app().browser.cwd(),
        pad.home.path(),
        "B didn't also go up"
    );
}

const MANY: &[&str] = &[
    "f01", "f02", "f03", "f04", "f05", "f06", "f07", "f08", "f09", "f10",
];

#[test]
fn folders_that_dont_fit_end_in_more_which_lists_them_all() {
    let mut pad = Pad::sized([1280.0, 800.0], with_sidebar(MANY));
    let shown = (0..pad.app().sidebar_rows())
        .filter(|&i| matches!(pad.app().sidebar_row(i), SidebarRow::Folder(_)))
        .count();
    assert!(shown < MANY.len(), "all {shown} folders fit");
    assert!(pad.harness.query_by_label("More…").is_some());
    to_first_folder(&mut pad);
    for _ in 0..shown {
        pad.press(Down);
    }
    assert_eq!(row(&pad), SidebarRow::More);
    pad.press(A);
    assert!(pad.app().more);
    assert_eq!(row(&pad), SidebarRow::Folder(shown));
    assert!(pad.harness.query_by_label("Exit").is_none());
    for _ in shown..MANY.len() - 1 {
        pad.press(Down);
    }
    assert_eq!(row(&pad), SidebarRow::Folder(MANY.len() - 1));
    pad.press(A);
    assert_eq!(pad.app().browser.cwd(), pad.path("f10"));
    to_sidebar(&mut pad);
    assert!(pad.app().more);
    assert_eq!(row(&pad), SidebarRow::Folder(MANY.len() - 1));
    pad.press(B);
    assert!(!pad.app().more);
    assert_eq!(row(&pad), SidebarRow::More);
    assert_eq!(
        pad.app().browser.cwd(),
        pad.path("f10"),
        "B left More without going up"
    );
}

#[test]
fn moving_a_folder_when_some_dont_fit_happens_in_the_full_list() {
    let mut pad = Pad::sized([1280.0, 800.0], with_sidebar(MANY));
    to_first_folder(&mut pad);
    pad.presses(&[Start, A]);
    assert!(pad.app().more);
    pad.presses(&[Down; 12]);
    assert_eq!(row(&pad), SidebarRow::Folder(MANY.len() - 1));
    pad.press(A);
    assert_eq!(saved(&pad).last(), Some(&pad.path("f01")));
    assert!(pad.app().more);
}

#[test]
fn growing_the_window_keeps_the_selected_row() {
    let mut pad = Pad::sized([1280.0, 800.0], with_sidebar(MANY));
    pad.go_to_sidebar_row(1);
    assert_eq!(row(&pad), SidebarRow::Exit);
    pad.harness.set_size(egui::vec2(1280.0, 1600.0));
    pad.harness.run_steps(3);
    assert!(pad.harness.query_by_label("More…").is_none());
    assert_eq!(row(&pad), SidebarRow::Exit);
}

#[test]
fn drives_sit_with_root_and_trash_and_stay_visible_when_folders_dont_fit() {
    let mut pad = Pad::sized([1280.0, 800.0], with_sidebar(MANY));
    let usb = crate::platform::storage::Volume {
        id: "usb".into(),
        label: "Ventoy".into(),
        mount: Some(pad.path("f01")),
        drive: "usb".into(),
    };
    pad.harness
        .state_mut()
        .storage
        .inject(crate::platform::storage::Event::Changed(vec![usb]));
    pad.harness.run_steps(3);
    pad.settle();
    let app = pad.app();
    let rows: Vec<SidebarRow> = (0..app.sidebar_rows())
        .map(|i| app.sidebar_row(i))
        .collect();
    let more = rows.iter().position(|r| *r == SidebarRow::More).unwrap();
    assert_eq!(rows[app.places.len()], SidebarRow::Volume(0));
    assert_eq!(rows[app.places.len() + 1], SidebarRow::Folder(0));
    assert_eq!(
        rows[more - 1],
        SidebarRow::Folder(more - app.places.len() - 2)
    );
    assert_eq!(rows[more + 1], SidebarRow::Exit);
    assert!(pad.harness.query_by_label("Ventoy").is_some());
    assert!(pad.harness.query_by_label("Exit").is_some());
}

#[test]
fn a_new_install_starts_with_home_named_home() {
    let mut pad = Pad::new(folders);
    let app = pad.app();
    let rows: Vec<SidebarRow> = (0..app.sidebar_rows())
        .map(|i| app.sidebar_row(i))
        .collect();
    assert_eq!(
        rows[..3],
        [
            SidebarRow::Place(0),
            SidebarRow::Place(1),
            SidebarRow::Place(2)
        ]
    );
    assert_eq!(rows[3], SidebarRow::Folder(0));
    assert_eq!(live(&pad), [pad.home.path().to_path_buf()]);
    assert!(pad.harness.query_by_label("Home").is_some());
    assert_eq!(
        saved(&pad),
        Vec::<PathBuf>::new(),
        "defaults aren't written until changed"
    );
    to_first_folder(&mut pad);
    assert_eq!(pad.app().sidebar_highlighted().0, "Home");
}

#[test]
fn rename_gives_a_sidebar_folder_its_own_name_and_empty_resets_it() {
    let mut pad = Pad::new(with_sidebar(&["alpha"]));
    to_first_folder(&mut pad);
    pad.press(Start);
    for label in ["Move", "Rename", "Remove from sidebar"] {
        assert!(
            pad.harness.query_by_label(label).is_some(),
            "no {label} tile"
        );
    }
    pad.presses(&[Right, A]);
    assert!(matches!(
        pad.app().app(),
        Some(EmbeddedApp::Name(app)) if app.text == "alpha"
    ));
    if let Some(EmbeddedApp::Name(name)) = pad.harness.state_mut().app_mut() {
        name.text = "Games".to_owned();
    }
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().submit_name(&ctx);
    pad.harness.run_steps(2);
    assert!(pad.app().app().is_none());
    assert_eq!(
        pad.notice().as_deref(),
        Some("Renamed alpha to Games in the sidebar")
    );
    assert_eq!(pad.app().sidebar_highlighted().0, "Games");
    let (settings, _) = Settings::load_from(pad.path(".config/filepad/settings.toml"));
    assert_eq!(
        settings.sidebar_folders()[0].label.as_deref(),
        Some("Games")
    );
    pad.presses(&[Start, Right, A]);
    if let Some(EmbeddedApp::Name(name)) = pad.harness.state_mut().app_mut() {
        name.text = "  ".to_owned();
    }
    let ctx = pad.harness.ctx.clone();
    pad.harness.state_mut().submit_name(&ctx);
    pad.harness.run_steps(2);
    assert_eq!(pad.app().sidebar_highlighted().0, "alpha");
    let (settings, _) = Settings::load_from(pad.path(".config/filepad/settings.toml"));
    assert_eq!(settings.sidebar_folders()[0].label, None);
}

fn shown_folders(pad: &Pad) -> usize {
    let app = pad.app();
    (0..app.sidebar_rows())
        .filter(|&i| matches!(app.sidebar_row(i), SidebarRow::Folder(_)))
        .count()
}

#[test]
fn a_move_cut_short_by_a_smaller_window_is_dropped_unsaved() {
    let mut pad = Pad::sized([1280.0, 800.0], with_sidebar(MANY));
    pad.harness.set_size(egui::vec2(1280.0, 1600.0));
    pad.harness.run_steps(3);
    let original: Vec<PathBuf> = MANY.iter().map(|name| pad.path(name)).collect();
    to_first_folder(&mut pad);
    pad.presses(&[Start, A]);
    assert!(!pad.app().more, "everything fits, so it moves in place");
    for _ in 0..MANY.len() {
        pad.press(Down);
    }
    assert_eq!(row(&pad), SidebarRow::Folder(MANY.len() - 1));
    pad.harness.set_size(egui::vec2(1280.0, 800.0));
    pad.harness.run_steps(3);
    assert_eq!(row(&pad), SidebarRow::More);
    pad.press(Down);
    assert!(pad.app().moving.is_none());
    assert_eq!(live(&pad), original);
    let renamed = pad.path("f05");
    pad.harness.state_mut().label_folder(&renamed, "Five");
    assert_eq!(saved(&pad), original, "a later save doesn't carry the move");
}

#[test]
fn a_drive_costs_exactly_one_folder_row() {
    let mut pad = Pad::sized([1280.0, 700.0], with_sidebar(MANY));
    let usb = crate::platform::storage::Volume {
        id: "usb".into(),
        label: "Ventoy".into(),
        mount: Some(pad.path("f01")),
        drive: "usb".into(),
    };
    for height in (700..=760).step_by(4) {
        pad.harness.set_size(egui::vec2(1280.0, height as f32));
        pad.harness.run_steps(3);
        pad.harness
            .state_mut()
            .storage
            .inject(crate::platform::storage::Event::Changed(Vec::new()));
        pad.harness.run_steps(3);
        let without = shown_folders(&pad);
        pad.harness
            .state_mut()
            .storage
            .inject(crate::platform::storage::Event::Changed(vec![usb.clone()]));
        pad.harness.run_steps(3);
        assert_eq!(shown_folders(&pad), without - 1, "at {height} px");
    }
}

#[test]
fn the_sidebar_wraps_around() {
    let mut pad = Pad::new(folders);
    pad.go_to_sidebar_row(1);
    assert_eq!(pad.app().sidebar_sel, pad.app().sidebar_rows() - 1);
    pad.press(Down);
    assert_eq!(pad.app().sidebar_sel, 0);
}

#[test]
fn sidebar_follows_selection_after_resizing_at_200_percent_and_allows_mouse_scrolling() {
    let mut pad = Pad::new(|home| {
        folders(home);
        let config = home.join(".config/filepad");
        fs::create_dir_all(&config).unwrap();
        fs::write(
            config.join("settings.toml"),
            "show_hidden = false\n[displays]\n'Unknown display-1280x800' = 200\n",
        )
        .unwrap();
    });
    pad.go_to_sidebar_row(1);
    pad.harness.run_steps(30);
    pad.settle();
    let visible = |pad: &Pad| {
        pad.harness
            .ctx
            .content_rect()
            .contains_rect(pad.harness.get_by_label("Exit").rect())
    };
    assert!(visible(&pad));
    pad.harness.set_size(egui::vec2(320.0, 200.0));
    pad.harness.run_steps(30);
    pad.settle();
    assert!(visible(&pad), "resizing hid the selected Exit row");
    assert_eq!(pad.app().focus, Focus::Sidebar);
    assert_eq!(
        pad.app().sidebar_row(pad.app().sidebar_sel),
        crate::app::sidebar::SidebarRow::Exit
    );
    pad.harness.get_by_label("Exit").hover();
    pad.harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 800.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    });
    pad.harness.run_steps(30);
    pad.settle();
    assert!(
        !visible(&pad),
        "mouse scrolling was pulled back to the selection"
    );
    pad.presses(&[Up, Down]);
    pad.harness.run_steps(30);
    pad.settle();
    assert!(
        visible(&pad),
        "controller navigation did not restore the selection"
    );
    pad.harness.set_size(egui::vec2(640.0, 400.0));
    pad.harness.run_steps(30);
    pad.settle();
    assert!(
        visible(&pad),
        "enlarging the window hid the selected Exit row"
    );
}
