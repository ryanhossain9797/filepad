use std::env;

use super::EnvChange;

#[cfg(target_os = "linux")]
mod pads;

#[cfg(target_os = "linux")]
pub use self::pads::PadFilter;

pub fn preload_without_overlay() -> Option<EnvChange> {
    let preload = env::var("LD_PRELOAD").ok()?;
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
