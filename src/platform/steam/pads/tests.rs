use std::io::Write;

use super::{PadFilter, STEAM_VIRTUAL_GAMEPAD, enabled, parse_vid_pids, vid_pid_list};

fn filter(allow_steam_virtual: bool, allowed: &[(u16, u16)], ignored: &[(u16, u16)]) -> PadFilter {
    PadFilter {
        allow_steam_virtual,
        allowed: allowed.to_vec(),
        ignored: ignored.to_vec(),
    }
}

#[test]
fn parses_sdl_vid_pid_lists() {
    assert_eq!(
        parse_vid_pids("0x28de/0x11ff,0x045e/0x028E"),
        vec![(0x28de, 0x11ff), (0x045e, 0x028e)]
    );
    assert_eq!(parse_vid_pids(""), vec![]);
    assert_eq!(parse_vid_pids("nonsense"), vec![]);
    assert_eq!(
        parse_vid_pids("0x1234/0x5678,0x9abc"),
        vec![(0x1234, 0x5678)]
    );
}

#[test]
fn truncates_ids_to_16_bits_like_sdl() {
    assert_eq!(parse_vid_pids("0x12345/0x1"), vec![(0x2345, 0x1)]);
}

#[test]
fn reads_lists_from_a_file_with_at() {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    write!(file, "0x0001/0x0002\n0x0003/0x0004").unwrap();
    let value = format!("@{}", file.path().display());
    assert_eq!(vid_pid_list(&value), vec![(1, 2), (3, 4)]);
    assert_eq!(vid_pid_list("@/nonexistent/filepad"), vec![]);
}

#[test]
fn reads_sdl_booleans() {
    for on in ["1", "true", "TRUE", "yes"] {
        assert!(enabled(on), "{on}");
    }
    for off in ["", "0", "false", "False"] {
        assert!(!enabled(off), "{off}");
    }
}

#[test]
fn steam_virtual_gamepad_counts_only_when_allowed() {
    let (vendor, product) = STEAM_VIRTUAL_GAMEPAD;
    assert!(filter(false, &[], &[]).skips(vendor, product));
    assert!(!filter(true, &[], &[]).skips(vendor, product));
    assert!(!filter(true, &[(1, 1)], &[]).skips(vendor, product));
}

#[test]
fn except_list_wins_over_ignore_list() {
    let only = filter(false, &[(1, 1)], &[(1, 1), (2, 2)]);
    assert!(!only.skips(1, 1));
    assert!(only.skips(2, 2));
    assert!(only.skips(3, 3));
}

#[test]
fn ignore_list_skips_listed_pads() {
    let ignoring = filter(false, &[], &[(2, 2)]);
    assert!(ignoring.skips(2, 2));
    assert!(!ignoring.skips(3, 3));
}
