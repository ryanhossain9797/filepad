use super::{Display, display_server};
use std::ffi::OsString;

fn name(value: &str) -> OsString {
    OsString::from(value)
}

#[test]
fn an_empty_wayland_display_means_x11_as_winit_decides() {
    let x11 = name(":0");
    assert_eq!(
        display_server(Some(&name("")), Some(&x11), false, None),
        Display::X11
    );
}

#[test]
fn a_named_wayland_display_is_wayland() {
    let (wayland, x11) = (name("wayland-0"), name(":0"));
    assert_eq!(
        display_server(Some(&wayland), Some(&x11), false, None),
        Display::Wayland
    );
}

#[test]
fn nothing_named_is_reported() {
    assert_eq!(
        display_server(None, Some(&name("")), false, None),
        Display::Unnamed
    );
}

#[test]
fn steam_input_on_a_wayland_desktop_uses_x11() {
    let (wayland, x11) = (name("wayland-0"), name(":0"));
    assert_eq!(
        display_server(Some(&wayland), Some(&x11), true, None),
        Display::X11ForSteamInput
    );
}

#[test]
fn steam_input_under_gamescope_keeps_its_wayland() {
    let (wayland, x11, gamescope) = (name("gamescope-0"), name(":0"), name("gamescope-0"));
    assert_eq!(
        display_server(Some(&wayland), Some(&x11), true, Some(&gamescope)),
        Display::Wayland
    );
}

#[test]
fn steam_input_without_xwayland_stays_on_wayland() {
    let wayland = name("wayland-0");
    assert_eq!(
        display_server(Some(&wayland), None, true, None),
        Display::Wayland
    );
}
