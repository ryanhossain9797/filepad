#[cfg(not(any(target_os = "linux", windows)))]
compile_error!("Filepad's platform layer has backends for Linux and Windows only");

pub mod clipboard;
pub mod display;
pub mod fs;
pub mod gamepad;
pub mod inhibit;
pub mod shell;
mod steam;
pub mod steam_client;
pub mod storage;
pub mod watch;
#[cfg(target_os = "linux")]
mod x11;

use std::ffi::OsString;
use std::sync::OnceLock;

#[cfg(test)]
mod tests;

#[cfg(target_os = "linux")]
pub use steam::PadFilter;

pub type EnvChange = (&'static str, String);

static CHILD_ENV: OnceLock<Vec<EnvChange>> = OnceLock::new();

pub fn prepare() -> bool {
    let child: Vec<EnvChange> = steam::preload_without_overlay().into_iter().collect();
    let _ = CHILD_ENV.set(child);
    #[cfg(target_os = "linux")]
    return x11::without_dpi();
    #[cfg(not(target_os = "linux"))]
    false
}

pub fn log_start(fit_to_output: bool) {
    let display = display_server(
        var_os("WAYLAND_DISPLAY").as_ref(),
        var_os("DISPLAY").as_ref(),
    );
    log::info!("display server: {display}; fitting to the monitor: {fit_to_output}");
    let steam_input = [
        (
            "SDL_GAMECONTROLLER_ALLOW_STEAM_VIRTUAL_GAMEPAD",
            var("SDL_GAMECONTROLLER_ALLOW_STEAM_VIRTUAL_GAMEPAD"),
        ),
        (
            "SDL_GAMECONTROLLER_IGNORE_DEVICES",
            var("SDL_GAMECONTROLLER_IGNORE_DEVICES"),
        ),
        (
            "SDL_GAMECONTROLLER_IGNORE_DEVICES_EXCEPT",
            var("SDL_GAMECONTROLLER_IGNORE_DEVICES_EXCEPT"),
        ),
    ];
    for (name, value) in steam_input {
        match value {
            Some(value) => log::info!("Steam Input: {name}={value}"),
            None => log::info!("Steam Input: {name} isn't set"),
        }
    }
    log::info!(
        "Steam overlay preloaded: {}",
        steam::preload_without_overlay().is_some()
    );
}

fn display_server(wayland: Option<&OsString>, x11: Option<&OsString>) -> &'static str {
    if is_set(wayland) {
        "Wayland"
    } else if is_set(x11) {
        "X11"
    } else {
        "none named"
    }
}

fn is_set(value: Option<&OsString>) -> bool {
    value.is_some_and(|value| !value.is_empty())
}

pub fn child_env() -> &'static [EnvChange] {
    CHILD_ENV.get().map_or(&[], Vec::as_slice)
}

pub fn var(name: &'static str) -> Option<String> {
    std::env::var(name).ok()
}

pub fn var_os(name: &'static str) -> Option<OsString> {
    std::env::var_os(name)
}
