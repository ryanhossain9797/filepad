use std::io::Write;

use rstest::rstest;

use super::super::enabled;
use super::{PadFilter, STEAM_VIRTUAL_GAMEPAD, parse_vid_pids, vid_pid_list};

fn filter(allow_steam_virtual: bool, allowed: &[(u16, u16)], ignored: &[(u16, u16)]) -> PadFilter {
    PadFilter {
        allow_steam_virtual,
        allowed: allowed.to_vec(),
        ignored: ignored.to_vec(),
    }
}

#[rstest]
#[case("0x28de/0x11ff,0x045e/0x028E", &[(0x28de, 0x11ff), (0x045e, 0x028e)])]
#[case("", &[])]
#[case("nonsense", &[])]
#[case("0x1234/0x5678,0x9abc", &[(0x1234, 0x5678)])]
#[case("0x12345/0x1", &[(0x2345, 0x1)])]
fn parses_sdl_vid_pid_lists_truncating_ids_to_16_bits_like_sdl(
    #[case] list: &str,
    #[case] want: &[(u16, u16)],
) {
    assert_eq!(parse_vid_pids(list), want, "{list:?}");
}

#[test]
fn reads_lists_from_a_file_with_at() {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    write!(file, "0x0001/0x0002\n0x0003/0x0004").unwrap();
    let value = format!("@{}", file.path().display());
    assert_eq!(vid_pid_list(&value), vec![(1, 2), (3, 4)]);
    assert_eq!(vid_pid_list("@/nonexistent/filepad"), vec![]);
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

#[rstest]
#[case("steam virtual, not allowed", filter(false, &[], &[]), STEAM_VIRTUAL_GAMEPAD, true)]
#[case("steam virtual, allowed", filter(true, &[], &[]), STEAM_VIRTUAL_GAMEPAD, false)]
#[case(
    "steam virtual, allowed, outside the except list",
    filter(true, &[(1, 1)], &[]),
    STEAM_VIRTUAL_GAMEPAD,
    false
)]
#[case(
    "in the except list and the ignore list",
    filter(false, &[(1, 1)], &[(1, 1), (2, 2)]),
    (1, 1),
    false
)]
#[case(
    "ignored, outside the except list",
    filter(false, &[(1, 1)], &[(1, 1), (2, 2)]),
    (2, 2),
    true
)]
#[case(
    "outside the except list",
    filter(false, &[(1, 1)], &[(1, 1), (2, 2)]),
    (3, 3),
    true
)]
#[case("in the ignore list", filter(false, &[], &[(2, 2)]), (2, 2), true)]
#[case("not in the ignore list", filter(false, &[], &[(2, 2)]), (3, 3), false)]
fn pads_are_skipped_by_sdls_rules(
    #[case] name: &str,
    #[case] pads: PadFilter,
    #[case] pad: (u16, u16),
    #[case] skipped: bool,
) {
    assert_eq!(pads.skip_reason(pad.0, pad.1).is_some(), skipped, "{name}");
}
