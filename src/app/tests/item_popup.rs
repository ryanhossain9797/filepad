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
