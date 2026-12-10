use super::DisplayServer;
use std::ffi::OsString;

fn choose(
    wayland: Option<&str>,
    x11: Option<&str>,
    steam_input: bool,
    gamescope: Option<&str>,
) -> DisplayServer {
    let named = |value: Option<&str>| value.map(OsString::from);
    let (wayland, x11, gamescope) = (named(wayland), named(x11), named(gamescope));
    DisplayServer::choose(
        wayland.as_ref(),
        x11.as_ref(),
        steam_input,
        gamescope.as_ref(),
    )
}

#[test]
fn an_empty_wayland_display_means_x11_as_winit_decides() {
    assert_eq!(
        choose(Some(""), Some(":0"), false, None),
        DisplayServer::X11
    );
}

#[test]
fn a_named_wayland_display_is_wayland() {
    assert_eq!(
        choose(Some("wayland-0"), Some(":0"), false, None),
        DisplayServer::Wayland
    );
}

#[test]
fn nothing_named_is_reported() {
    assert_eq!(choose(None, Some(""), false, None), DisplayServer::Unnamed);
}

#[test]
fn steam_input_on_a_wayland_desktop_uses_x11() {
    assert_eq!(
        choose(Some("wayland-0"), Some(":0"), true, None),
        DisplayServer::X11ForSteamInput
    );
}

#[test]
fn steam_input_in_gaming_mode_is_plain_x11() {
    assert_eq!(
        choose(Some(""), Some(":1"), true, Some("gamescope-0")),
        DisplayServer::X11
    );
}

#[test]
fn steam_input_under_a_gamescope_exposing_wayland_keeps_wayland() {
    assert_eq!(
        choose(Some("gamescope-0"), Some(":1"), true, Some("gamescope-0")),
        DisplayServer::Wayland
    );
}

#[test]
fn steam_input_without_xwayland_stays_on_wayland() {
    assert_eq!(
        choose(Some("wayland-0"), None, true, None),
        DisplayServer::Wayland
    );
}
