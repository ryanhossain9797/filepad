use egui::{Key, Modifiers};
use rstest::rstest;

use super::layout::{Cap, KEYS};
use super::{Keyboard, Meta, Moved, Press, Slot};
use crate::input::Input;

fn focus_key(keyboard: &mut Keyboard, wanted: Key) {
    let i = KEYS
        .iter()
        .position(|k| match k.cap {
            Cap::Char { key, .. } | Cap::Named { key, .. } => key == wanted,
            _ => false,
        })
        .unwrap();
    keyboard.focus = Slot::Key(i);
}

fn focus_cap(keyboard: &mut Keyboard, wanted: Cap) {
    let i = KEYS.iter().position(|k| k.cap == wanted).unwrap();
    keyboard.focus = Slot::Key(i);
}

fn focused_key(keyboard: &Keyboard) -> Option<Key> {
    match keyboard.focus {
        Slot::Key(i) => match KEYS[i].cap {
            Cap::Char { key, .. } | Cap::Named { key, .. } => Some(key),
            _ => None,
        },
        Slot::Meta(_) => None,
    }
}

#[test]
fn starts_on_g_and_types_it() {
    let mut keyboard = Keyboard::new();
    assert_eq!(focused_key(&keyboard), Some(Key::G));
    assert_eq!(keyboard.activate(), Some(Press::Text("g".to_owned())));
}

#[rstest]
#[case(2)]
#[case(3)]
#[case(4)]
#[case(5)]
#[case(6)]
fn every_row_spans_the_same_width(#[case] row: usize) {
    let main: f32 = KEYS
        .iter()
        .filter(|k| k.row == row && k.x < 15.0)
        .map(|k| k.width)
        .sum();
    assert!(
        (main - 15.0).abs() < f32::EPSILON,
        "row {row} is {main} wide"
    );
}

#[test]
fn shift_is_sticky_and_caps_flips_letters_only() {
    let mut keyboard = Keyboard::new();
    focus_cap(&mut keyboard, Cap::Shift);
    assert_eq!(keyboard.activate(), None);
    focus_key(&mut keyboard, Key::A);
    assert_eq!(keyboard.activate(), Some(Press::Text("A".to_owned())));
    assert_eq!(keyboard.activate(), Some(Press::Text("A".to_owned())));
    focus_key(&mut keyboard, Key::Num1);
    assert_eq!(keyboard.activate(), Some(Press::Text("!".to_owned())));

    keyboard.reset();
    focus_cap(&mut keyboard, Cap::Caps);
    keyboard.activate();
    focus_key(&mut keyboard, Key::A);
    assert_eq!(keyboard.activate(), Some(Press::Text("A".to_owned())));
    focus_key(&mut keyboard, Key::Num1);
    assert_eq!(keyboard.activate(), Some(Press::Text("1".to_owned())));
}

#[test]
fn ctrl_turns_characters_into_key_chords() {
    let mut keyboard = Keyboard::new();
    focus_cap(&mut keyboard, Cap::Ctrl);
    keyboard.activate();
    focus_key(&mut keyboard, Key::C);
    let Some(Press::Key { key, modifiers, .. }) = keyboard.activate() else {
        panic!("expected a key chord");
    };
    assert_eq!(key, Key::C);
    assert!(modifiers.ctrl && modifiers.command && !modifiers.shift);
}

#[test]
fn shift_reaches_named_keys_for_selection() {
    let mut keyboard = Keyboard::new();
    focus_cap(&mut keyboard, Cap::Shift);
    keyboard.activate();
    focus_key(&mut keyboard, Key::ArrowLeft);
    assert_eq!(
        keyboard.activate(),
        Some(Press::Key {
            key: Key::ArrowLeft,
            modifiers: Modifiers::SHIFT,
            text: None,
        })
    );
}

#[test]
fn reset_clears_modifiers_and_returns_home() {
    let mut keyboard = Keyboard::new();
    for cap in [Cap::Shift, Cap::Ctrl, Cap::Alt, Cap::Caps] {
        focus_cap(&mut keyboard, cap);
        keyboard.activate();
    }
    keyboard.reset();
    assert_eq!(keyboard.modifiers(), Modifiers::NONE);
    assert!(!keyboard.caps);
    assert_eq!(focused_key(&keyboard), Some(Key::G));
}

#[test]
fn navigation_follows_columns_and_leaves_from_the_top() {
    let mut keyboard = Keyboard::new();
    focus_key(&mut keyboard, Key::Insert);
    keyboard.navigate(Input::Up);
    assert_eq!(focused_key(&keyboard), Some(Key::F12));
    focus_key(&mut keyboard, Key::Q);
    keyboard.navigate(Input::Down);
    assert_eq!(focused_key(&keyboard), Some(Key::A));
    keyboard.navigate(Input::Left);
    assert!(matches!(keyboard.focus, Slot::Key(i) if KEYS[i].cap == Cap::Caps));
    keyboard.navigate(Input::Left);
    assert!(matches!(keyboard.focus, Slot::Key(i) if KEYS[i].cap == Cap::Caps));

    for _ in 0..4 {
        keyboard.navigate(Input::Up);
    }
    assert!(matches!(keyboard.focus, Slot::Meta(_)));
    assert_eq!(keyboard.navigate(Input::Up), Moved::LeftTop);
}

#[test]
fn the_top_row_offers_the_meta_actions_and_hide() {
    let mut keyboard = Keyboard::new();
    keyboard.set_meta(Meta::TERMINAL);
    keyboard.focus = Slot::Meta(0);
    assert_eq!(keyboard.activate(), Some(Press::Meta(Meta::Paste)));
    keyboard.navigate(Input::Right);
    assert_eq!(keyboard.activate(), Some(Press::Meta(Meta::Hide)));
    keyboard.navigate(Input::Right);
    assert_eq!(keyboard.activate(), Some(Press::Meta(Meta::Hide)));
}

#[test]
fn only_typing_keys_repeat() {
    let mut keyboard = Keyboard::new();
    assert!(keyboard.repeats());
    focus_cap(&mut keyboard, Cap::Backspace);
    assert!(keyboard.repeats());
    focus_key(&mut keyboard, Key::ArrowDown);
    assert!(keyboard.repeats());
    for cap in [Cap::Shift, Cap::Caps, Cap::Enter] {
        focus_cap(&mut keyboard, cap);
        assert!(!keyboard.repeats());
    }
    focus_key(&mut keyboard, Key::Escape);
    assert!(!keyboard.repeats());
    keyboard.focus = Slot::Meta(0);
    assert!(!keyboard.repeats());
}

#[test]
fn alt_chords_keep_the_character_they_would_type() {
    let mut keyboard = Keyboard::new();
    focus_cap(&mut keyboard, Cap::Alt);
    keyboard.activate();
    focus_key(&mut keyboard, Key::B);
    let Some(Press::Key {
        key,
        modifiers,
        text,
    }) = keyboard.activate()
    else {
        panic!("expected a key chord");
    };
    assert_eq!((key, text.as_deref()), (Key::B, Some("b")));
    assert!(modifiers.alt && !modifiers.ctrl);
}
