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
fn parses_sdl_vid_pid_lists_truncating_ids_to_16_bits_like_sdl() {
    for (list, want) in [
        (
            "0x28de/0x11ff,0x045e/0x028E",
            vec![(0x28de, 0x11ff), (0x045e, 0x028e)],
        ),
        ("", vec![]),
        ("nonsense", vec![]),
        ("0x1234/0x5678,0x9abc", vec![(0x1234, 0x5678)]),
        ("0x12345/0x1", vec![(0x2345, 0x1)]),
    ] {
        assert_eq!(parse_vid_pids(list), want, "{list:?}");
    }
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
fn pads_are_skipped_by_sdls_rules() {
    let steam = STEAM_VIRTUAL_GAMEPAD;
    for (name, pads, pad, skipped) in [
        (
            "steam virtual, not allowed",
            filter(false, &[], &[]),
            steam,
            true,
        ),
        (
            "steam virtual, allowed",
            filter(true, &[], &[]),
            steam,
            false,
        ),
        (
            "steam virtual, allowed, outside the except list",
            filter(true, &[(1, 1)], &[]),
            steam,
            false,
        ),
        (
            "in the except list and the ignore list",
            filter(false, &[(1, 1)], &[(1, 1), (2, 2)]),
            (1, 1),
            false,
        ),
        (
            "ignored, outside the except list",
            filter(false, &[(1, 1)], &[(1, 1), (2, 2)]),
            (2, 2),
            true,
        ),
        (
            "outside the except list",
            filter(false, &[(1, 1)], &[(1, 1), (2, 2)]),
            (3, 3),
            true,
        ),
        (
            "in the ignore list",
            filter(false, &[], &[(2, 2)]),
            (2, 2),
            true,
        ),
        (
            "not in the ignore list",
            filter(false, &[], &[(2, 2)]),
            (3, 3),
            false,
        ),
    ] {
        assert_eq!(pads.skips(pad.0, pad.1), skipped, "{name}");
    }
}
