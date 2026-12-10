use super::EnvChange;

#[cfg(target_os = "linux")]
mod pads;

#[cfg(target_os = "linux")]
pub use self::pads::PadFilter;

pub fn input_on() -> bool {
    enabled(&super::var("SDL_GAMECONTROLLER_ALLOW_STEAM_VIRTUAL_GAMEPAD").unwrap_or_default())
}

fn enabled(value: &str) -> bool {
    !(value.is_empty() || value.starts_with('0') || value.eq_ignore_ascii_case("false"))
}

pub fn preload_without_overlay() -> Option<EnvChange> {
    let preload = super::var("LD_PRELOAD")?;
    Some(("LD_PRELOAD", without_overlay(&preload)?))
}

fn without_overlay(preload: &str) -> Option<String> {
    let overlay = |entry: &str| entry.ends_with("/gameoverlayrenderer.so");
    let entries = preload.split([' ', ':']).filter(|entry| !entry.is_empty());
    entries.clone().any(overlay).then(|| {
        entries
            .filter(|entry| !overlay(entry))
            .collect::<Vec<_>>()
            .join(" ")
    })
}

#[cfg(test)]
mod tests;
