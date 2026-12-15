use std::time::{Duration, Instant};

use super::gamepad::PadButton;
use super::{Input, Mapper, REPEAT_DELAY, REPEAT_INTERVAL};

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

#[test]
fn a_direction_fires_on_press_then_repeats() {
    let start = Instant::now();
    let mut mapper = Mapper::default();
    mapper.pad(PadButton::Down, true, start);
    assert_eq!(
        mapper.take(start),
        (vec![Input::Down], Some(start + REPEAT_DELAY))
    );
    assert_eq!(
        mapper.take(start + REPEAT_DELAY.saturating_sub(ms(1))).0,
        vec![]
    );

    let first = start + REPEAT_DELAY;
    assert_eq!(
        mapper.take(first),
        (vec![Input::Down], Some(first + REPEAT_INTERVAL))
    );
    assert_eq!(mapper.take(first + REPEAT_INTERVAL).0, vec![Input::Down]);
}

#[test]
fn releasing_stops_the_repeat() {
    let start = Instant::now();
    let mut mapper = Mapper::default();
    mapper.pad(PadButton::Right, true, start);
    mapper.take(start);
    mapper.pad(PadButton::Right, false, start + ms(100));
    assert_eq!(mapper.take(start + ms(1000)), (vec![], None));
}

#[test]
fn releasing_another_button_keeps_the_repeat() {
    let start = Instant::now();
    let mut mapper = Mapper::default();
    mapper.pad(PadButton::Up, true, start);
    mapper.take(start);
    mapper.pad(PadButton::South, true, start + ms(10));
    mapper.pad(PadButton::South, false, start + ms(20));
    assert_eq!(mapper.take(start + ms(20)).0, vec![Input::Confirm]);
    assert_eq!(mapper.take(start + REPEAT_DELAY).0, vec![Input::Up]);
}

#[test]
fn buttons_fire_once_on_press() {
    let start = Instant::now();
    let mut mapper = Mapper::default();
    mapper.pad(PadButton::South, true, start);
    mapper.pad(PadButton::East, true, start);
    mapper.pad(PadButton::Start, true, start);
    assert_eq!(
        mapper.take(start),
        (vec![Input::Confirm, Input::Back, Input::Menu], None)
    );
    assert_eq!(mapper.take(start + ms(1000)).0, vec![]);
}

#[test]
fn the_right_stick_scrolls_and_repeats() {
    let start = Instant::now();
    let mut mapper = Mapper::default();
    mapper.pad(PadButton::RightStickUp, true, start);
    assert_eq!(mapper.take(start).0, vec![Input::ScrollUp]);
    assert_eq!(mapper.take(start + REPEAT_DELAY).0, vec![Input::ScrollUp]);
}

#[test]
fn north_and_west_are_unmapped() {
    let start = Instant::now();
    let mut mapper = Mapper::default();
    mapper.pad(PadButton::North, true, start);
    mapper.pad(PadButton::West, true, start);
    assert_eq!(mapper.take(start), (vec![], None));
}

#[test]
fn held_counts_from_the_press_and_resets_on_release_or_a_new_direction() {
    let start = Instant::now();
    let mut mapper = Mapper::default();
    assert_eq!(mapper.held(start), Duration::ZERO);
    mapper.pad(PadButton::Right, true, start);
    assert_eq!(mapper.held(start + ms(1500)), ms(1500));
    mapper.pad(PadButton::Left, true, start + ms(2000));
    assert_eq!(mapper.held(start + ms(2100)), ms(100));
    mapper.pad(PadButton::Left, false, start + ms(2200));
    assert_eq!(mapper.held(start + ms(3000)), Duration::ZERO);
    mapper.pad(PadButton::South, true, start + ms(3000));
    assert_eq!(mapper.held(start + ms(4000)), Duration::ZERO);
}

#[test]
fn confirm_repeats_only_while_asked_to() {
    let start = Instant::now();
    let mut mapper = Mapper::default();
    mapper.pad(PadButton::South, true, start);
    assert_eq!(mapper.take(start).0, vec![Input::Confirm]);
    assert_eq!(mapper.take(start + ms(2000)).0, vec![]);
    mapper.pad(PadButton::South, false, start + ms(2000));

    mapper.repeat_confirm = true;
    mapper.pad(PadButton::South, true, start);
    assert_eq!(mapper.take(start).0, vec![Input::Confirm]);
    assert_eq!(mapper.take(start + REPEAT_DELAY).0, vec![Input::Confirm]);

    mapper.repeat_confirm = false;
    assert_eq!(mapper.take(start + ms(2000)).0, vec![]);
    mapper.repeat_confirm = true;
    assert_eq!(mapper.take(start + ms(3000)).0, vec![]);
}

#[test]
fn presses_are_dropped_and_a_held_direction_forgotten_while_another_window_has_focus() {
    let start = Instant::now();
    let mut mapper = Mapper::default();
    mapper.focus(true);
    mapper.pad(PadButton::Right, true, start);
    mapper.focus(false);
    mapper.pad(PadButton::South, true, start);
    assert_eq!(mapper.take(start + REPEAT_DELAY), (vec![], None));
    mapper.focus(true);
    mapper.pad(PadButton::South, true, start);
    assert_eq!(mapper.take(start).0, vec![Input::Confirm]);
}

#[test]
fn a_window_that_never_reports_focus_keeps_every_press() {
    let start = Instant::now();
    let mut mapper = Mapper::default();
    mapper.focus(false);
    mapper.pad(PadButton::South, true, start);
    assert_eq!(mapper.take(start).0, vec![Input::Confirm]);
}

#[test]
fn another_press_ends_a_held_confirm_before_its_repeat_is_due() {
    let start = Instant::now();
    let mut mapper = Mapper {
        repeat_confirm: true,
        ..Mapper::default()
    };
    mapper.pad(PadButton::South, true, start);
    assert_eq!(mapper.take(start).0, vec![Input::Confirm]);
    mapper.pad(PadButton::East, true, start + REPEAT_DELAY);
    assert_eq!(mapper.take(start + REPEAT_DELAY), (vec![Input::Back], None));
    mapper.pad(PadButton::South, false, start + ms(2000));
    mapper.pad(PadButton::South, true, start + ms(2000));
    assert_eq!(mapper.take(start + ms(2000)).0, vec![Input::Confirm]);
}
