use rstest::rstest;

use egui::Align2;

use super::{half_span, label_side, seconds, tick_step};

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

#[rstest]
#[case::later_with_room(1.0, 600.0, Align2::LEFT_BOTTOM)]
#[case::later_at_the_right_edge(59.0, 950.0, Align2::RIGHT_BOTTOM)]
#[case::earlier_with_room(-1.0, 400.0, Align2::RIGHT_BOTTOM)]
#[case::earlier_at_the_left_edge(-59.0, 50.0, Align2::LEFT_BOTTOM)]
#[case::in_step(0.0, 500.0, Align2::LEFT_BOTTOM)]
fn the_subtitle_label_goes_outward_unless_it_would_be_cut_off(
    #[case] delay: f64,
    #[case] line: f32,
    #[case] want: Align2,
) {
    assert_eq!(label_side(delay, line, 130.0, (0.0, 1000.0)), want);
}
