use super::*;

#[test]
fn an_embedded_image_within_the_limits_is_allowed() {
    assert!(allowed(1, 1));
    assert!(allowed(16_384, 8_192));
}

#[test]
fn an_embedded_image_beyond_the_limits_is_not() {
    assert!(!allowed(16_385, 1));
    assert!(!allowed(1, 16_385));
    assert!(!allowed(16_384, 8_193));
}

#[test]
fn data_that_isnt_an_image_doesnt_fit() {
    assert!(!fits(b"not an image"));
}
