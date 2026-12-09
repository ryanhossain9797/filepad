use evdev::KeyCode;
use rstest::rstest;

use std::sync::mpsc;

use super::{Axis, Sightings, has_pad_buttons, quantize_stick, release_all};
use crate::input::gamepad::PadButton;

fn pad(keys: &[KeyCode]) -> bool {
    has_pad_buttons(|key| keys.contains(&key))
}

#[rstest]
#[case(
    "a full controller",
    &[KeyCode::BTN_SOUTH, KeyCode::BTN_EAST, KeyCode::BTN_START],
    true
)]
#[case(
    "a left Joy-Con",
    &[
        KeyCode::BTN_TL,
        KeyCode::BTN_SELECT,
        KeyCode::BTN_DPAD_UP,
        KeyCode::BTN_DPAD_DOWN,
        KeyCode::BTN_DPAD_LEFT,
        KeyCode::BTN_DPAD_RIGHT,
    ],
    true
)]
#[case(
    "a right Joy-Con",
    &[KeyCode::BTN_EAST, KeyCode::BTN_SOUTH, KeyCode::BTN_START],
    true
)]
#[case(
    "a keyboard",
    &[KeyCode::KEY_A, KeyCode::KEY_ENTER, KeyCode::KEY_UP],
    false
)]
#[case("a mouse", &[KeyCode::BTN_LEFT, KeyCode::BTN_RIGHT], false)]
fn devices_with_face_or_dpad_buttons_are_pads(
    #[case] what: &str,
    #[case] keys: &[KeyCode],
    #[case] want: bool,
) {
    assert_eq!(pad(keys), want, "{what}");
}

#[rstest]
#[case(0.0, 0, 0)]
#[case(0.49, 0, 0)]
#[case(0.5, 0, 1)]
#[case(-0.5, 0, -1)]
#[case(-0.49, 0, 0)]
#[case(0.4, 1, 1)]
#[case(0.35, 1, 1)]
#[case(0.34, 1, 0)]
#[case(-0.4, -1, -1)]
#[case(-0.34, -1, 0)]
#[case(-0.4, 1, -1)]
fn the_stick_presses_past_half_and_releases_only_near_the_centre(
    #[case] value: f32,
    #[case] current: i8,
    #[case] want: i8,
) {
    assert_eq!(
        quantize_stick(value, current),
        want,
        "{value} from {current}"
    );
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

#[test]
fn a_device_is_logged_again_once_it_can_be_read_and_after_it_returns() {
    let node = std::path::Path::new("/dev/input/event17");
    let present = std::collections::HashSet::from([node.to_owned()]);
    let mut sightings = Sightings::default();
    assert!(sightings.unreadable(node));
    assert!(!sightings.unreadable(node));
    assert!(sightings.readable(node));
    assert!(!sightings.readable(node));
    sightings.forget_missing(&present);
    assert!(!sightings.readable(node));
    sightings.forget_missing(&std::collections::HashSet::new());
    assert!(sightings.readable(node));
}
