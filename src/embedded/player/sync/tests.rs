use rstest::rstest;

use super::{half_span, seconds, tick_step};

#[rstest]
#[case::in_step(0.0, 5.0, 1.0)]
#[case::a_little_late(1.2, 5.0, 1.0)]
#[case::past_the_default_view(-6.3, 8.0, 1.0)]
#[case::far_off(25.0, 26.0, 5.0)]
#[case::the_largest_delay(60.0, 61.0, 10.0)]
fn the_view_widens_to_keep_the_subtitle_line_inside(
    #[case] delay: f64,
    #[case] span: f64,
    #[case] step: f64,
) {
    assert_eq!(half_span(delay), span);
    assert!(delay.abs() < half_span(delay));
    assert_eq!(tick_step(span), step);
}

#[rstest]
#[case::in_step(0.0, "0.0 s")]
#[case::rounding_noise(-0.000_000_01, "0.0 s")]
#[case::earlier(-1.2, "-1.2 s")]
#[case::later(0.3, "+0.3 s")]
fn delays_read_in_tenths_with_a_sign(#[case] delay: f64, #[case] want: &str) {
    assert_eq!(seconds(delay), want);
}
