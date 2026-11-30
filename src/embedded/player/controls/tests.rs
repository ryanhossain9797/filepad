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

fn syncing() -> Controls {
    let mut ui = Controls::default();
    ui.handle(Input::Right, 0.0, state(true), &Layout::new(1, 0, 1));
    ui.menu = Some(Menu::Sync);
    ui
}

#[rstest]
#[case::track_left_moves_earlier(0, Input::Left, Action::Delay(-0.1), 0)]
#[case::track_right_moves_later(0, Input::Right, Action::Delay(0.1), 0)]
#[case::down_lands_on_the_value(0, Input::Down, Action::Ignore, 2)]
#[case::up_returns_to_the_track(4, Input::Up, Action::Ignore, 0)]
#[case::left_stops_at_minus(1, Input::Left, Action::Ignore, 1)]
#[case::right_stops_at_done(5, Input::Right, Action::Ignore, 5)]
#[case::minus(1, Input::Confirm, Action::Delay(-0.1), 1)]
#[case::the_value_resets(2, Input::Confirm, Action::ResetDelay, 2)]
#[case::plus(3, Input::Confirm, Action::Delay(0.1), 3)]
#[case::reset(4, Input::Confirm, Action::ResetDelay, 4)]
fn the_sync_panel_moves_between_the_track_and_its_buttons(
    #[case] focus: usize,
    #[case] input: Input,
    #[case] want: Action,
    #[case] focus_after: usize,
) {
    let mut ui = syncing();
    ui.sync_focus = focus;
    assert_eq!(
        ui.handle(input, 1.0, state(true), &Layout::new(1, 0, 1)),
        want
    );
    assert_eq!(ui.sync_focus, focus_after);
    assert_eq!(ui.menu, Some(Menu::Sync));
}

#[rstest]
#[case::done(Input::Confirm, 5)]
#[case::back(Input::Back, 0)]
fn done_and_back_close_only_the_sync_panel(#[case] input: Input, #[case] focus: usize) {
    let mut ui = syncing();
    ui.sync_focus = focus;
    assert_eq!(
        ui.handle(input, 1.0, state(true), &Layout::new(1, 0, 1)),
        Action::Ignore
    );
    assert_eq!(ui.menu, None);
    assert!(ui.bar.visible);
}

#[test]
fn the_sync_panel_stays_up_while_idle() {
    let mut ui = syncing();
    assert!(ui.tick(100.0).is_none());
    assert_eq!(ui.menu, Some(Menu::Sync));
    assert!(ui.bar.visible);
}
