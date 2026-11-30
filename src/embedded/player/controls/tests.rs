use rstest::rstest;

use super::*;
use crate::ui::autohide::HIDE_AFTER;

fn state(paused: bool) -> State {
    State {
        paused,
        seekable: true,
        ..State::default()
    }
}

#[test]
fn hiding_resets_focus_and_directional_reveal_does_not_seek() {
    let mut ui = Controls::default();
    ui.handle(Input::Right, 0.0, state(false), &Layout::new(1, 0, 1));
    ui.seek = true;
    ui.menu = Some(Menu::Tracks);
    ui.selected = 12;
    ui.hide();
    assert_eq!(
        ui.handle(Input::Right, 1.0, state(false), &Layout::new(1, 0, 1)),
        Action::Ignore
    );
    assert!(ui.bar.visible);
    assert_eq!(ui.button, 0);
    assert!(!ui.seek);
    assert_eq!(ui.menu, None);
    assert_eq!(ui.selected, 0);
}

#[test]
fn hidden_a_reveals_on_pause_but_keeps_resuming_hidden() {
    let mut ui = Controls::default();
    ui.hide();
    assert_eq!(
        ui.handle(Input::Confirm, 1.0, state(false), &Layout::new(1, 0, 1)),
        Action::Run(Command::TogglePause)
    );
    assert!(ui.bar.visible);
    ui.hide();
    assert_eq!(
        ui.handle(Input::Confirm, 2.0, state(true), &Layout::new(1, 0, 1)),
        Action::Run(Command::TogglePause)
    );
    assert!(!ui.bar.visible);
}

#[test]
fn auto_hide_hides_paused_volume_and_start_reveals_default_focus() {
    let mut ui = Controls::default();
    ui.handle(Input::Right, 1.0, state(true), &Layout::new(1, 0, 1));
    ui.menu = Some(Menu::Volume);
    assert!(ui.tick(3.99).is_some());
    assert!(ui.tick(4.0).is_none());
    assert!(!ui.bar.visible);
    assert_eq!(ui.menu, None);
    ui.handle(Input::Menu, 5.0, state(true), &Layout::new(1, 0, 1));
    assert!(ui.bar.visible);
    assert_eq!(ui.button, 0);
    ui.handle(Input::Menu, 5.1, state(true), &Layout::new(1, 0, 1));
    assert!(!ui.bar.visible);
}

#[test]
fn b_hides_all_visible_ui_then_exits_when_already_hidden() {
    let mut ui = Controls {
        menu: Some(Menu::Volume),
        ..Controls::default()
    };
    assert_eq!(
        ui.handle(Input::Back, 0.0, state(false), &Layout::new(1, 0, 1)),
        Action::Ignore
    );
    assert!(!ui.bar.visible);
    assert_eq!(ui.menu, None);
    assert_eq!(
        ui.handle(Input::Back, 0.1, state(false), &Layout::new(1, 0, 1)),
        Action::Close
    );
    ui.hide();
    assert_eq!(
        ui.handle(Input::Back, 0.2, state(false), &Layout::new(1, 0, 1)),
        Action::Close
    );
}

#[test]
fn seeking_requires_the_seekbar_and_a_seekable_source() {
    let mut ui = Controls::default();
    assert_eq!(
        ui.handle(Input::Right, 0.0, state(false), &Layout::new(1, 0, 1)),
        Action::Ignore
    );
    assert_eq!(ui.button, 1);
    ui.handle(Input::Up, 0.1, state(false), &Layout::new(1, 0, 1));
    assert_eq!(
        ui.handle(Input::Right, 0.2, state(false), &Layout::new(1, 0, 1)),
        Action::Run(Command::Seek(SEEK_STEP))
    );
    assert_eq!(
        ui.handle(Input::Left, 0.3, State::default(), &Layout::new(1, 0, 1)),
        Action::Ignore
    );
    ui.handle(Input::Down, 0.4, state(false), &Layout::new(1, 0, 1));
    assert_eq!(
        ui.handle(Input::Confirm, 0.5, state(false), &Layout::new(1, 0, 1)),
        Action::Open(Menu::Volume)
    );
}

#[test]
fn b_at_the_auto_hide_deadline_still_hides_the_visible_controls() {
    let mut controls = Controls::default();
    controls.touch(0.0);
    assert_eq!(
        controls.handle(Input::Back, HIDE_AFTER, state(false), &Layout::new(1, 0, 1)),
        Action::Ignore
    );
    assert!(!controls.bar.visible);
}

#[test]
fn track_navigation_crosses_groups_without_sharing_rows_or_wrapping_horizontally() {
    let mut controls = Controls {
        menu: Some(Menu::Tracks),
        ..Controls::default()
    };
    let layout = Layout::new(3, 2, 6);
    for (input, selected) in [
        (Input::Right, 1),
        (Input::Right, 1),
        (Input::Down, 3),
        (Input::Left, 2),
        (Input::Left, 2),
        (Input::Right, 3),
        (Input::Right, 4),
        (Input::Down, 5),
        (Input::Up, 2),
        (Input::Up, 0),
    ] {
        controls.handle(input, 0.0, state(false), &layout);
        assert_eq!(controls.selected, selected);
    }
}

#[test]
fn track_picker_stays_visible_for_reading_until_explicitly_hidden() {
    let mut controls = Controls {
        menu: Some(Menu::Tracks),
        ..Controls::default()
    };
    controls.touch(0.0);
    assert_eq!(controls.tick(60.0), None);
    assert!(controls.bar.visible);
    assert_eq!(controls.menu, Some(Menu::Tracks));
    assert_eq!(
        controls.handle(Input::Back, 60.0, state(false), &Layout::new(1, 0, 1)),
        Action::Ignore
    );
    assert!(!controls.bar.visible);
}

#[rstest]
#[case(0, 10.0)]
#[case(499, 10.0)]
#[case(500, 30.0)]
#[case(1000, 60.0)]
#[case(1500, 120.0)]
#[case(60_000, 120.0)]
fn seek_steps_grow_every_half_second_and_stop_at_two_minutes(#[case] held: u64, #[case] step: f64) {
    let ms = std::time::Duration::from_millis;
    assert_eq!(seek_step(ms(held)), step, "{held} ms");
}
