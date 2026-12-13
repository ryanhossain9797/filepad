#[cfg(not(any(target_os = "linux", windows)))]
compile_error!("Filepad's platform layer has backends for Linux and Windows only");

pub mod clipboard;
pub mod display;
mod display_server;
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
use std::io;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

pub use display_server::DisplayServer;
#[cfg(target_os = "linux")]
pub use steam::PadFilter;

pub type EnvChange = (&'static str, String);

static CHILD_ENV: OnceLock<Vec<EnvChange>> = OnceLock::new();

pub struct Startup {
    pub display: DisplayServer,
    pub fit_to_output: bool,
}

pub fn prepare() -> Startup {
    let child: Vec<EnvChange> = steam::preload_without_overlay().into_iter().collect();
    let _ = CHILD_ENV.set(child);
    let display = DisplayServer::from_env();
    #[cfg(target_os = "linux")]
    let fit_to_output = matches!(
        display,
        DisplayServer::X11 | DisplayServer::X11ForSteamInput
    ) && x11::without_dpi();
    #[cfg(not(target_os = "linux"))]
    let fit_to_output = false;
    Startup {
        display,
        fit_to_output,
    }
}

#[cfg(target_os = "linux")]
pub fn event_loop(display: DisplayServer) -> Option<eframe::EventLoopBuilderHook> {
    (display == DisplayServer::X11ForSteamInput).then(x11::event_loop)
}

#[cfg(not(target_os = "linux"))]
pub fn event_loop(_display: DisplayServer) -> Option<eframe::EventLoopBuilderHook> {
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

pub fn child_env() -> &'static [EnvChange] {
    CHILD_ENV.get().map_or(&[], Vec::as_slice)
}

pub fn spawn_detached(command: &mut Command) -> io::Result<()> {
    for (name, value) in child_env() {
        if value.is_empty() {
            command.env_remove(name);
        } else {
            command.env(name, value);
        }
    }
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub fn run_program(program: &Path) -> io::Result<()> {
    let mut command = Command::new(program);
    if let Some(folder) = program.parent() {
        command.current_dir(folder);
    }
    spawn_detached(&mut command)
}

pub fn var(name: &'static str) -> Option<String> {
    std::env::var(name).ok()
}

pub fn var_os(name: &'static str) -> Option<OsString> {
    std::env::var_os(name)
}

#[cfg(test)]
mod tests;
