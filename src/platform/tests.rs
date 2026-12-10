use super::display_server;
use std::ffi::OsString;

#[test]
fn an_empty_wayland_display_means_x11_as_winit_decides() {
    let x11 = OsString::from(":0");
    assert_eq!(display_server(Some(&OsString::new()), Some(&x11)), "X11");
}

#[test]
fn a_named_wayland_display_is_wayland() {
    let wayland = OsString::from("wayland-0");
    let x11 = OsString::from(":0");
    assert_eq!(display_server(Some(&wayland), Some(&x11)), "Wayland");
}

#[test]
fn nothing_named_is_reported() {
    assert_eq!(display_server(None, Some(&OsString::new())), "none named");
}
