use rstest::rstest;

use super::{Outcome, apply, pasted};
use crate::ui::keyboard::Meta;

fn outcome(text: &str, cursor: (usize, usize), copied: Option<&str>) -> Outcome {
    Outcome {
        text: text.to_owned(),
        cursor,
        copied: copied.map(str::to_owned),
    }
}

#[test]
fn select_all_selects_every_character() {
    assert_eq!(
        apply("héllo", (2, 2), Meta::SelectAll, None),
        Some(outcome("héllo", (0, 5), None))
    );
}

#[test]
fn copy_cut_delete_and_crop_use_the_selection() {
    let text = "photo.jpg";
    assert_eq!(
        apply(text, (0, 5), Meta::Copy, None),
        Some(outcome(text, (0, 5), Some("photo")))
    );
    assert_eq!(
        apply(text, (0, 5), Meta::Cut, None),
        Some(outcome(".jpg", (0, 0), Some("photo")))
    );
    assert_eq!(
        apply(text, (5, 9), Meta::Delete, None),
        Some(outcome("photo", (5, 5), None))
    );
    assert_eq!(
        apply(text, (0, 5), Meta::Crop, None),
        Some(outcome("photo", (0, 5), None))
    );
}

#[rstest]
#[case(Meta::Copy)]
#[case(Meta::Cut)]
#[case(Meta::Delete)]
#[case(Meta::Crop)]
fn selection_actions_do_nothing_without_a_selection(#[case] meta: Meta) {
    assert_eq!(apply("abc", (1, 1), meta, None), None);
}

#[test]
fn paste_replaces_the_selection_and_handles_wide_characters() {
    assert_eq!(
        apply("caf é", (3, 4), Meta::Paste, Some("é".to_owned())),
        Some(outcome("caféé", (4, 4), None))
    );
    assert_eq!(apply("abc", (1, 1), Meta::Paste, None), None);
    assert_eq!(
        apply("ab", (2, 2), Meta::Paste, Some("中文".to_owned())),
        Some(outcome("ab中文", (4, 4), None))
    );
}

#[test]
fn pasted_text_uses_the_editors_line_breaks() {
    assert_eq!(pasted("one\r\ntwo\rthree\n", false), "one\ntwo\nthree\n");
    assert_eq!(pasted("one\r\ntwo\rthree\n", true), "onetwothree");
}
