use super::without_overlay;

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
