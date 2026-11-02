use evdev::KeyCode;

use std::sync::mpsc;

use super::{Axis, has_pad_buttons, release_all};
use crate::input::gamepad::PadButton;

fn pad(keys: &[KeyCode]) -> bool {
    has_pad_buttons(|key| keys.contains(&key))
}

#[test]
fn full_controllers_count() {
    assert!(pad(&[
        KeyCode::BTN_SOUTH,
        KeyCode::BTN_EAST,
        KeyCode::BTN_START
    ]));
}

#[test]
fn both_halves_of_a_joycon_pair_count() {
    let left = [
        KeyCode::BTN_TL,
        KeyCode::BTN_SELECT,
        KeyCode::BTN_DPAD_UP,
        KeyCode::BTN_DPAD_DOWN,
        KeyCode::BTN_DPAD_LEFT,
        KeyCode::BTN_DPAD_RIGHT,
    ];
    let right = [KeyCode::BTN_EAST, KeyCode::BTN_SOUTH, KeyCode::BTN_START];
    assert!(pad(&left));
    assert!(pad(&right));
}

#[test]
fn keyboards_and_mice_dont_count() {
    assert!(!pad(&[KeyCode::KEY_A, KeyCode::KEY_ENTER, KeyCode::KEY_UP]));
    assert!(!pad(&[KeyCode::BTN_LEFT, KeyCode::BTN_RIGHT]));
}

#[test]
fn a_pad_that_goes_away_releases_what_it_held() {
    let (tx, rx) = mpsc::channel();
    let mut stick = Axis::new(PadButton::Left, PadButton::Right);
    let mut hat = Axis::new(PadButton::Up, PadButton::Down);
    stick.set(1, &tx);
    let mut down = vec![PadButton::South];
    rx.try_iter().for_each(drop);

    release_all(&mut down, [&mut stick, &mut hat], &tx);
    let released: Vec<_> = rx.try_iter().map(|e| (e.button, e.pressed)).collect();
    assert_eq!(
        released,
        [(PadButton::South, false), (PadButton::Right, false)]
    );
    assert_eq!(down, Vec::<PadButton>::new());
}
