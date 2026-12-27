use rstest::rstest;

use super::*;

fn identity(serial: u32) -> Vec<u8> {
    let mut data = vec![0; 128];
    data[..8].copy_from_slice(&[0, 255, 255, 255, 255, 255, 255, 0]);
    data[8..10].copy_from_slice(&((4u16 << 10) | (5 << 5) | 0x0c).to_be_bytes());
    data[10..12].copy_from_slice(&42u16.to_le_bytes());
    data[12..16].copy_from_slice(&serial.to_le_bytes());
    data[57] = 0xfc;
    data[59..72].copy_from_slice(b"Living room  ");
    checksum(&mut data);
    data
}

fn checksum(data: &mut [u8]) {
    data[127] = 0;
    data[127] = 0u8.wrapping_sub(
        data[..127]
            .iter()
            .fold(0u8, |sum, byte| sum.wrapping_add(*byte)),
    );
}

fn connector(name: &str, serial: u32, enabled: bool) -> Connector {
    Connector {
        name: name.to_owned(),
        display: edid(&identity(serial)),
        enabled,
    }
}

#[test]
fn edid_identity_is_stable_across_connectors_and_distinguishes_serials() {
    let tv = edid(&identity(123)).unwrap();
    assert_eq!(tv.name, "Living room");
    assert!(tv.key.starts_with("DEL-002a-0000007b-"));
    assert_ne!(tv.key, edid(&identity(124)).unwrap().key);
    for name in ["HDMI-A-1", "DP-2"] {
        let connectors = [connector(name, 123, true)];
        assert_eq!(identify(&connectors, Some(name), [3840, 2160], false), tv);
    }
}

#[test]
fn broken_and_short_edids_fall_back_instead_of_inventing_an_identity() {
    assert!(edid(&[]).is_none());
    let mut data = identity(1);
    data[15] ^= 1;
    assert!(edid(&data).is_none());
    data[8] = 0;
    data[9] = 0;
    checksum(&mut data);
    assert!(edid(&data).is_none());
    assert_eq!(
        identify(&[], Some("DP-1"), [1920, 1080], false).key,
        "DP-1-1920x1080"
    );
}

#[test]
fn desktop_matches_the_connector_and_handles_x11_hdmi_names() {
    let connectors = [connector("eDP-1", 1, true), connector("HDMI-A-1", 2, true)];
    assert_eq!(
        identify(&connectors, Some("HDMI-1"), [1920, 1080], false),
        edid(&identity(2)).unwrap()
    );
    assert_eq!(
        identify(&connectors, Some("eDP-1"), [1280, 800], false),
        edid(&identity(1)).unwrap()
    );
    assert_eq!(
        identify(&connectors, Some("DP-9"), [1920, 1080], false).key,
        "DP-9-1920x1080"
    );
}

#[test]
fn fit_mode_prefers_the_active_external_display_and_undocks_to_the_panel() {
    let mut connectors = [connector("eDP-1", 1, true), connector("HDMI-A-1", 2, true)];
    assert_eq!(
        identify(&connectors, Some("Virtual-1"), [3840, 2160], true),
        edid(&identity(2)).unwrap()
    );
    connectors[1].enabled = false;
    assert_eq!(
        identify(&connectors, Some("Virtual-1"), [1280, 800], true),
        edid(&identity(1)).unwrap()
    );
}

#[test]
fn sysfs_scan_ignores_disconnected_outputs_and_accepts_missing_edid() {
    let dir = tempfile::tempdir().unwrap();
    for (name, status) in [("card0-eDP-1", "connected"), ("card1-DP-1", "disconnected")] {
        let path = dir.path().join(name);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("status"), status).unwrap();
        fs::write(path.join("enabled"), "enabled").unwrap();
    }
    let connectors = scan(dir.path());
    assert_eq!(connectors.len(), 1);
    assert_eq!(
        identify(&connectors, None, [1280, 800], true).key,
        "eDP-1-1280x800"
    );
}

#[rstest]
#[case("eDP-1", 1)]
#[case("DP-2", 3)]
#[case("HDMI-1", 4)]
fn fit_mode_uses_the_matching_monitor_before_the_virtual_output_fallback(
    #[case] name: &str,
    #[case] serial: u32,
) {
    let connectors = [
        connector("eDP-1", 1, true),
        connector("DP-1", 2, true),
        connector("DP-2", 3, true),
        connector("HDMI-A-1", 4, true),
    ];
    assert_eq!(
        identify(&connectors, Some(name), [3840, 2160], true),
        edid(&identity(serial)).unwrap(),
        "wrong zoom identity for {name}",
    );
}

#[test]
fn the_watcher_picks_up_a_docked_display_and_wakes_the_ui() {
    let dir = tempfile::tempdir().unwrap();
    for (name, enabled) in [("card0-eDP-1", "enabled"), ("card0-DP-1", "disabled")] {
        let path = dir.path().join(name);
        fs::create_dir(&path).unwrap();
        fs::write(path.join("status"), "connected").unwrap();
        fs::write(path.join("enabled"), enabled).unwrap();
    }
    let ctx = egui::Context::default();
    let watcher = watch(ctx.clone(), dir.path().to_path_buf());
    let key = || identify(&watcher.connectors(), None, [1280, 800], true).key;
    assert_eq!(key(), "eDP-1-1280x800");
    for _ in 0..3 {
        ctx.run_ui(egui::RawInput::default(), |_| {})
            .textures_delta
            .clear();
    }
    assert!(!ctx.has_requested_repaint());
    fs::write(dir.path().join("card0-eDP-1/enabled"), "disabled").unwrap();
    fs::write(dir.path().join("card0-DP-1/enabled"), "enabled").unwrap();
    let deadline = std::time::Instant::now() + Duration::from_secs(5);
    while key() != "DP-1-1280x800" {
        assert!(
            std::time::Instant::now() < deadline,
            "the dock was never noticed"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(ctx.has_requested_repaint());
}

#[test]
fn amdgpu_x11_names_match_their_kernel_connectors() {
    let connectors = [
        connector("eDP-1", 1, true),
        connector("DP-1", 2, true),
        connector("HDMI-A-2", 3, true),
    ];
    let display = |name| identify(&connectors, Some(name), [1920, 1080], false);
    assert_eq!(display("DisplayPort-0"), edid(&identity(2)).unwrap());
    assert_eq!(display("HDMI-A-1"), edid(&identity(3)).unwrap());
    assert_eq!(display("eDP"), edid(&identity(1)).unwrap());
    assert_eq!(display("DP-1"), edid(&identity(2)).unwrap());
}

#[rstest]
#[case::without_fit(false)]
#[case::with_fit(true)]
fn the_same_connector_name_on_two_gpus_isnt_guessed(#[case] fit: bool) {
    let connectors = [connector("DP-1", 1, true), connector("DP-1", 2, true)];
    assert_eq!(
        identify(&connectors, Some("DP-1"), [2560, 1440], fit).key,
        "DP-1-2560x1440"
    );
}

#[rstest]
#[case("DP-0")]
#[case("HDMI-0")]
fn nvidia_x11_names_are_not_renumbered(#[case] name: &str) {
    let connectors = [connector("DP-1", 1, true), connector("HDMI-A-1", 2, true)];
    assert_eq!(
        identify(&connectors, Some(name), [1920, 1080], false).key,
        format!("{name}-1920x1080")
    );
}

#[test]
fn dropping_the_watcher_ends_its_thread_even_with_nothing_to_report() {
    let dir = tempfile::tempdir().unwrap();
    for _ in 0..5 {
        let watcher = watch(egui::Context::default(), dir.path().to_path_buf());
        let (done, ended) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            drop(watcher);
            let _ = done.send(());
        });
        assert!(
            ended.recv_timeout(Duration::from_secs(10)).is_ok(),
            "the watcher's thread never ended"
        );
    }
}
