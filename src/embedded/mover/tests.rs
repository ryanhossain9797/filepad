use rstest::rstest;

use super::fraction;
use crate::files::operation::State;

#[rstest]
#[case::bytes_part_way((300, 1000), vec![State::Working], 0.3)]
#[case::failed_part_way((300, 1000), vec![State::Failed("disk full".into())], 0.3)]
#[case::skipped_with_bytes_left((300, 1000), vec![State::Done, State::Skipped("why".into())], 0.3)]
#[case::all_done_before_the_last_bytes_arrive((940, 1000), vec![State::Done, State::As("a (2)".into())], 1.0)]
#[case::items_only((0, 0), vec![State::Done, State::Failed("no".into()), State::Waiting, State::Working], 0.5)]
#[case::nothing_yet((0, 0), vec![State::Waiting], 0.0)]
fn the_ring_follows_bytes_then_items_and_is_full_only_when_everything_succeeded(
    #[case] bytes: (u64, u64),
    #[case] states: Vec<State>,
    #[case] expected: f32,
) {
    assert!((fraction(bytes, states.iter()) - expected).abs() < 1e-6);
}
