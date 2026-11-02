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
fn the_mouse_wheel_scrolls_a_folder_that_was_just_opened() {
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
        app.entries.iter().any(|e| e.name == "zz.txt")
    });
    pad.harness.run_steps(10);
    pad.settle();
    assert_eq!(pad.selected_name(), "folder-00");
    assert!(pad.harness.query_by_label("New file").is_none());
}
