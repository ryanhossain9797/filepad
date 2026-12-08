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
#[cfg(target_os = "linux")]
mod x11;

use std::ffi::OsString;
use std::sync::OnceLock;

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

pub fn child_env() -> &'static [EnvChange] {
    CHILD_ENV.get().map_or(&[], Vec::as_slice)
}

pub fn var(name: &'static str) -> Option<String> {
    std::env::var(name).ok()
}

pub fn var_os(name: &'static str) -> Option<OsString> {
    std::env::var_os(name)
}
