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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Display {
    Wayland,
    X11,
    X11ForSteamInput,
    Unnamed,
}

impl Display {
    fn label(self) -> &'static str {
        match self {
            Self::Wayland => "Wayland",
            Self::X11 => "X11",
            Self::X11ForSteamInput => {
                "X11, because Steam Input can't see a Wayland window's focus on a desktop"
            }
            Self::Unnamed => "none named",
        }
    }
}

pub struct Startup {
    pub display: Display,
    pub fit_to_output: bool,
}

pub fn prepare() -> Startup {
    let child: Vec<EnvChange> = steam::preload_without_overlay().into_iter().collect();
    let _ = CHILD_ENV.set(child);
    let display = display_server(
        var_os("WAYLAND_DISPLAY").as_ref(),
        var_os("DISPLAY").as_ref(),
        steam::input_on(),
        var_os("GAMESCOPE_WAYLAND_DISPLAY").as_ref(),
    );
    #[cfg(target_os = "linux")]
    let fit_to_output =
        matches!(display, Display::X11 | Display::X11ForSteamInput) && x11::without_dpi();
    #[cfg(not(target_os = "linux"))]
    let fit_to_output = false;
    Startup {
        display,
        fit_to_output,
    }
}

#[cfg(target_os = "linux")]
pub fn event_loop(display: Display) -> Option<eframe::EventLoopBuilderHook> {
    (display == Display::X11ForSteamInput).then(x11::event_loop)
}

#[cfg(not(target_os = "linux"))]
pub fn event_loop(_display: Display) -> Option<eframe::EventLoopBuilderHook> {
    None
}

pub fn log_start(startup: &Startup) {
    log::info!(
        "display server: {}; fitting to the monitor: {}",
        startup.display.label(),
        startup.fit_to_output
    );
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

fn display_server(
    wayland: Option<&OsString>,
    x11: Option<&OsString>,
    steam_input: bool,
    gamescope: Option<&OsString>,
) -> Display {
    match (is_set(wayland), is_set(x11)) {
        (true, true) if steam_input && !is_set(gamescope) => Display::X11ForSteamInput,
        (true, _) => Display::Wayland,
        (false, true) => Display::X11,
        (false, false) => Display::Unnamed,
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
