use super::time_left;

#[test]
fn time_left_reads_in_seconds_minutes_then_hours() {
    assert_eq!(time_left(41.2), "42 s left");
    assert_eq!(time_left(61.0), "about 2 min left");
    assert_eq!(time_left(3600.0 * 2.0 + 60.0 * 5.0), "about 2 h 5 min left");
}
