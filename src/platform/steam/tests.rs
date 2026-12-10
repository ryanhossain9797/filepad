use rstest::rstest;

use super::{enabled, without_overlay};

#[test]
fn drops_only_steams_overlay_from_the_preload() {
    let overlay = "/home/deck/.steam/ubuntu12_32/gameoverlayrenderer.so";
    let overlay64 = "/home/deck/.steam/ubuntu12_64/gameoverlayrenderer.so";
    assert_eq!(
        without_overlay(&format!("{overlay}:/usr/lib/libmine.so {overlay64}")).as_deref(),
        Some("/usr/lib/libmine.so")
    );
    assert_eq!(
        without_overlay(&format!("{overlay} {overlay64}")).as_deref(),
        Some("")
    );
    assert_eq!(without_overlay("/a.so::/b.so"), None);
}

#[rstest]
#[case("1", true)]
#[case("true", true)]
#[case("TRUE", true)]
#[case("yes", true)]
#[case("", false)]
#[case("0", false)]
#[case("false", false)]
#[case("False", false)]
fn reads_sdl_booleans(#[case] value: &str, #[case] want: bool) {
    assert_eq!(enabled(value), want, "{value}");
}
