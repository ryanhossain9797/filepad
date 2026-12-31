use super::*;

fn name_text(pad: &Pad) -> String {
    match pad.app().app() {
        Some(EmbeddedApp::Name(name)) => name.text.clone(),
        _ => panic!("the Name app isn't open"),
    }
}

#[test]
fn the_keyboard_is_shown_by_default_and_types_into_the_name() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A]);
    assert!(pad.app().keyboard_shown());
    pad.press(A);
    assert_eq!(name_text(&pad), "g.txt");
    pad.presses(&[Right, A]);
    assert_eq!(name_text(&pad), "gh.txt");
}

#[test]
fn b_hides_the_keyboard_first_and_start_brings_it_back() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A]);
    pad.press(B);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Name(_))));
    assert!(!pad.app().keyboard_shown());
    let saved = fs::read_to_string(pad.path(".config/filepad/settings.toml")).unwrap();
    assert!(saved.contains("keyboard_visible = false"));
    pad.press(Start);
    assert!(pad.app().keyboard_shown());
    pad.presses(&[B, B]);
    assert!(pad.app().app().is_none());
}

#[test]
fn b_while_a_is_held_on_a_key_only_hides_the_keyboard() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A]);
    let held = Instant::now()
        .checked_sub(Duration::from_millis(500))
        .unwrap();
    pad.harness.state_mut().input.pad(A, true, held);
    pad.harness.step();
    assert!(name_text(&pad).starts_with('g'));
    std::thread::sleep(Duration::from_millis(150));
    send(&mut pad, B, true);
    assert!(!pad.app().keyboard_shown());
    assert!(name_text(&pad).starts_with('g'));
    let created: Vec<_> = fs::read_dir(pad.path(""))
        .unwrap()
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter(|name| name.starts_with('g'))
        .collect();
    assert!(created.is_empty(), "{created:?}");
}

#[test]
fn the_keyboard_preference_carries_to_the_next_app() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A, Start]);
    assert!(!pad.app().keyboard_shown());
    pad.press(B);
    assert!(pad.app().app().is_none());
    pad.press(A);
    assert!(matches!(pad.app().app(), Some(EmbeddedApp::Name(_))));
    assert!(!pad.app().keyboard_shown());
}

#[test]
fn sticky_shift_types_capitals_until_turned_off() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A]);
    pad.presses(&[Down, Left, Left, Left, Left, Left, A]);
    pad.presses(&[Up, Right, Right, Right, Right, Right, A, A]);
    assert_eq!(name_text(&pad), "GG.txt");
    pad.presses(&[Down, Left, Left, Left, Left, Left, A]);
    pad.presses(&[Up, Right, Right, Right, Right, Right, A]);
    assert_eq!(name_text(&pad), "GGg.txt");
}

#[test]
fn select_all_cut_and_paste_through_the_meta_row() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A]);
    pad.presses(&[Up, Up, Up, Up, Left, Left, A]);
    pad.presses(&[Right, A]);
    assert_eq!(name_text(&pad), "");
    pad.presses(&[Right, Right, Right, Right, A]);
    assert_eq!(name_text(&pad), "New file.txt");
}

#[test]
fn pasting_into_a_name_drops_line_breaks() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A]);
    pad.harness
        .state_mut()
        .clipboard
        .set_text("two\nlines\r\n".to_owned());
    pad.presses(&[Up, Up, Up, Up, Right, Right, Right, A]);
    assert_eq!(name_text(&pad), "twolines.txt");
}

#[test]
fn shift_and_the_arrow_keys_select_text() {
    let mut pad = Pad::new(folders);
    pad.presses(&[Up, Right, A, A]);
    assert_eq!(name_text(&pad), "g.txt");
    pad.presses(&[Down, Left, Left, Left, Left, Left, A]);
    pad.presses(&[Down, Right, Right, Right, Right, Right, A]);
    let ctx = pad.harness.ctx.clone();
    assert!(pad.app().has_text_selection(&ctx));
    pad.presses(&[Up, Up, Up, Up, A]);
    assert_eq!(name_text(&pad), ".txt");
}
