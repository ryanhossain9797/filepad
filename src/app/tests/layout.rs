use super::*;

#[test]
fn actions_remain_above_folders_and_up_down_crosses_the_row_break() {
    let mut pad = Pad::new(folders);
    let first = pad.harness.get_by_label("alpha").rect();
    let action = pad.harness.get_by_label("Clipboard empty").rect();
    assert!(action.bottom() < first.top());
    assert_eq!(pad.app().layout().column(pad.app().grid_sel), 0);
    pad.press(Up);
    assert_eq!(pad.app().grid_sel, 0);
    pad.press(Down);
    assert_eq!(pad.selected_name(), "alpha");
    pad.press(Left);
    assert_eq!(pad.app().focus, Focus::Sidebar);
    pad.press(Right);
    assert_eq!(pad.selected_name(), "alpha");
    pad.press(Up);
    pad.presses(&[Right, Right, Right, Right, Down]);
    assert_eq!(pad.selected_name(), "beta");
}

#[test]
fn narrow_grid_keeps_sections_separate_and_scrolls_to_the_selection_after_resize() {
    let mut pad = Pad::new(|home| {
        for i in 0..30 {
            fs::create_dir(home.join(format!("folder-{i:02}"))).unwrap();
        }
    });
    for _ in 0..28 {
        pad.press(Right);
    }
    assert_eq!(pad.selected_name(), "folder-28");
    pad.harness.set_size(egui::vec2(640.0, 400.0));
    pad.harness.run_steps(30);
    pad.settle();
    assert_eq!(pad.selected_name(), "folder-28");
    assert!(
        pad.harness
            .ctx
            .content_rect()
            .contains_rect(pad.harness.get_by_label("folder-28").rect())
    );
    let first_content = pad.app().special_count();
    let layout = pad.app().layout();
    assert!(layout.row(first_content) > layout.row(first_content - 1));
    pad.harness.state_mut().select(0);
    pad.harness.run_steps(30);
    pad.settle();
    for _ in 0..pad.app().layout().rows() {
        pad.press(Down);
    }
    let selected = pad.selected_name();
    assert!(selected.starts_with("folder-"));
    assert!(
        pad.harness
            .ctx
            .content_rect()
            .contains_rect(pad.harness.get_by_label(&selected).rect())
    );
}

#[test]
fn a_window_that_grows_after_opening_shows_the_top_of_the_folder() {
    let mut pad = Pad::sized([1280.0, 240.0], |home| {
        for i in 0..30 {
            fs::create_dir(home.join(format!("folder-{i:02}"))).unwrap();
        }
    });
    assert_eq!(pad.selected_name(), "folder-00");
    pad.harness.set_size(egui::vec2(1280.0, 800.0));
    pad.harness.run_steps(30);
    pad.settle();
    let screen = pad.harness.ctx.content_rect();
    assert!(screen.contains_rect(pad.harness.get_by_label("New file").rect()));
    assert!(screen.contains_rect(pad.harness.get_by_label("folder-00").rect()));
    pad.harness.run();
}

#[test]
fn entering_a_folder_from_far_down_shows_its_top() {
    let mut pad = Pad::new(|home| {
        for i in 0..80 {
            fs::create_dir(home.join(format!("folder-{i:02}"))).unwrap();
        }
        for i in 0..80 {
            fs::create_dir(home.join(format!("folder-79/inner-{i:02}"))).unwrap();
        }
    });
    let last = pad.app().tile_count() - 1;
    pad.harness.state_mut().select(last);
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(pad.selected_name(), "folder-79");
    pad.press(A);
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(pad.selected_name(), "inner-00");
    let screen = pad.harness.ctx.content_rect();
    assert!(screen.contains_rect(pad.harness.get_by_label("New file").rect()));
    pad.harness.run();
    pad.press(B);
    pad.harness.run_steps(3);
    pad.settle();
    assert_eq!(pad.selected_name(), "folder-79");
    assert!(screen.contains_rect(pad.harness.get_by_label("folder-79").rect()));
}

#[test]
fn an_outside_change_keeps_a_folder_scrolled_by_the_mouse_wheel() {
    let mut pad = Pad::new(|home| {
        for i in 0..80 {
            fs::create_dir(home.join(format!("folder-{i:02}"))).unwrap();
        }
    });
    pad.harness.get_by_label("folder-00").hover();
    pad.harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -800.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    });
    pad.harness.run_steps(30);
    pad.settle();
    assert!(pad.harness.query_by_label("New file").is_none());
    fs::write(pad.path("zz.txt"), "made elsewhere").unwrap();
    pad.until("the folder to refresh", |app| {
        app.browser.entries().iter().any(|e| e.name == "zz.txt")
    });
    pad.harness.run_steps(10);
    pad.settle();
    assert_eq!(pad.selected_name(), "folder-00");
    assert!(pad.harness.query_by_label("New file").is_none());
}

#[test]
fn the_settings_folder_zooms_live_reflows_and_saves() {
    let mut pad = Pad::new(folders);
    let cols = pad.app().cols;
    pad.go_to_sidebar_row(0);
    pad.press(A);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
    assert_eq!(pad.app().focus, Focus::Grid);
    assert_eq!(pad.app().tile_count(), 6);
    assert!(pad.harness.query_by_label("Settings").is_some());
    assert!(pad.harness.query_by_label("Zoom +").is_some());
    assert!(pad.harness.query_by_label("Zoom −").is_some());
    assert!(pad.harness.query_by_label("Reset zoom").is_some());
    assert!(pad.harness.query_by_label("Hidden files").is_some());
    pad.press(A);
    assert_eq!(pad.app().scale.percent(), 110);
    assert!(pad.app().cols < cols);
    assert!(
        fs::read_to_string(pad.path(".config/filepad/settings.toml"))
            .unwrap()
            .contains("= 110")
    );
    pad.presses(&[Right, A, A]);
    assert_eq!(pad.app().scale.percent(), 90);
    pad.presses(&[Right, A]);
    assert_eq!(pad.app().scale.percent(), 100);
    pad.press(B);
    assert!(matches!(
        pad.app().browser.view(),
        View::Settings(Page::Main)
    ));
    pad.presses(&[Left, Left, Left, Down, A]);
    pad.settle();
    assert!(matches!(pad.app().browser.view(), View::Folder));
    assert_eq!(pad.app().browser.cwd(), Path::new("/"));
}

#[test]
fn action_menus_keep_the_controller_selection_and_hints_visible_at_200_percent() {
    let mut pad = Pad::new(|home| {
        fs::write(home.join("note.txt"), "sample").unwrap();
        let config = home.join(".config/filepad");
        fs::create_dir_all(&config).unwrap();
        fs::write(
            config.join("settings.toml"),
            "show_hidden = false\n[displays]\n'Unknown display-1280x800' = 200\n",
        )
        .unwrap();
    });
    assert_eq!(pad.app().scale.percent(), 200);
    pad.press(Start);
    pad.pick("Delete");
    let visible = |pad: &Pad, label: &str, hint: &str| {
        let tile = pad.harness.get_by_label(label).rect();
        let footer = pad.harness.get_by_label(hint).rect();
        let screen = pad.harness.ctx.content_rect();
        assert!(
            screen.contains_rect(tile),
            "{label} is clipped: {tile:?} in {screen:?}"
        );
        assert!(
            screen.contains_rect(footer),
            "hint is clipped: {footer:?} in {screen:?}"
        );
        assert!(
            tile.bottom() <= footer.top(),
            "{label} {tile:?} overlaps the hint {footer:?} in {screen:?}"
        );
    };
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Delete", "A  Select    B  Close");
    pad.harness.get_by_label("Delete").hover();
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
        !pad.harness
            .ctx
            .content_rect()
            .contains_rect(pad.harness.get_by_label("Delete").rect()),
        "mouse scrolling should not be pulled back to the controller selection"
    );
    pad.pick("Cut");
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Cut", "A  Select    B  Close");
    pad.pick("Delete");
    pad.press(A);
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Cancel", "A  Confirm    B  Back");
    pad.press(Right);
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Delete forever", "A  Confirm    B  Back");
    pad.press(B);
    pad.harness.set_size(egui::vec2(320.0, 200.0));
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Delete", "A  Select    B  Close");
    pad.press(A);
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Cancel", "A  Confirm    B  Back");
    assert!(
        pad.harness.ctx.content_rect().contains_rect(
            pad.harness
                .get_by_label("Delete forever? This can't be undone.")
                .rect()
        )
    );
    pad.press(Right);
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Delete forever", "A  Confirm    B  Back");
    assert!(
        pad.harness.ctx.content_rect().contains_rect(
            pad.harness
                .get_by_label("Delete forever? This can't be undone.")
                .rect()
        )
    );
    pad.presses(&[B, B, Start]);
    pad.harness.run_steps(30);
    pad.settle();
    visible(&pad, "Cut", "A  Select    B  Close");
    assert!(pad.path("note.txt").exists());
}

#[test]
fn zoom_greys_out_at_its_limits() {
    let mut pad = Pad::new(folders);
    pad.go_to_sidebar_row(0);
    pad.press(A);
    pad.presses(&[A; 12]);
    assert_eq!(pad.app().scale.percent(), 200);
    assert!(
        !pad.app()
            .action_option(Action::Zoom(crate::ui::scale::ZoomAction::In))
            .2
    );
    assert!(
        pad.app()
            .action_option(Action::Zoom(crate::ui::scale::ZoomAction::Out))
            .2
    );
}

#[test]
fn the_decks_screen_fits_seven_tiles_a_row_with_nothing_left_over() {
    let pad = Pad::new(|home| {
        for i in 0..9 {
            fs::create_dir(home.join(format!("folder {i}"))).unwrap();
        }
    });
    assert_eq!(pad.app().cols, 7);
    let mut rows: Vec<egui::Rect> = Vec::new();
    let mut tile = 0.0;
    for rect in pad
        .harness
        .query_all_by_role(egui::accesskit::Role::Button)
        .map(|node| node.rect())
        .filter(|rect| (rect.height() - widgets::TILE.y).abs() < 0.5)
    {
        tile = rect.width();
        match rows
            .iter_mut()
            .find(|row| (row.top() - rect.top()).abs() < 0.5)
        {
            Some(row) => *row = row.union(rect),
            None => rows.push(rect),
        }
    }
    assert!(tile >= widgets::TILE_MIN_WIDTH);
    let widest = rows.iter().map(egui::Rect::width).fold(0.0, f32::max);
    assert!(
        (widest - (tile * 7.0 + 12.0 * 6.0)).abs() < 0.5,
        "rows: {rows:?}"
    );
}
