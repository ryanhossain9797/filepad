use std::fs;

const STEAM_VIRTUAL_GAMEPAD: (u16, u16) = (0x28de, 0x11ff);

pub struct PadFilter {
    allow_steam_virtual: bool,
    allowed: Vec<(u16, u16)>,
    ignored: Vec<(u16, u16)>,
}

impl PadFilter {
    pub fn from_env() -> Self {
        Self {
            allow_steam_virtual: enabled(
                &crate::platform::var("SDL_GAMECONTROLLER_ALLOW_STEAM_VIRTUAL_GAMEPAD")
                    .unwrap_or_default(),
            ),
            allowed: vid_pid_list(
                &crate::platform::var("SDL_GAMECONTROLLER_IGNORE_DEVICES_EXCEPT")
                    .unwrap_or_default(),
            ),
            ignored: vid_pid_list(
                &crate::platform::var("SDL_GAMECONTROLLER_IGNORE_DEVICES").unwrap_or_default(),
            ),
        }
    }

    pub fn skip_reason(&self, vendor: u16, product: u16) -> Option<&'static str> {
        let pad = (vendor, product);
        if pad == STEAM_VIRTUAL_GAMEPAD {
            return (!self.allow_steam_virtual).then_some(
                "Steam's virtual gamepad, and SDL_GAMECONTROLLER_ALLOW_STEAM_VIRTUAL_GAMEPAD isn't on",
            );
        }
        if !self.allowed.is_empty() {
            return (!self.allowed.contains(&pad))
                .then_some("not in SDL_GAMECONTROLLER_IGNORE_DEVICES_EXCEPT");
        }
        self.ignored
            .contains(&pad)
            .then_some("in SDL_GAMECONTROLLER_IGNORE_DEVICES")
    }
}

fn enabled(value: &str) -> bool {
    !(value.is_empty() || value.starts_with('0') || value.eq_ignore_ascii_case("false"))
}

fn vid_pid_list(value: &str) -> Vec<(u16, u16)> {
    match value.strip_prefix('@') {
        Some(file) => parse_vid_pids(&fs::read_to_string(file).unwrap_or_default()),
        None => parse_vid_pids(value),
    }
}

fn parse_vid_pids(text: &str) -> Vec<(u16, u16)> {
    let numbers: Vec<u16> = text
        .split("0x")
        .skip(1)
        .map(|rest| {
            let digits = rest
                .find(|c: char| !c.is_ascii_hexdigit())
                .unwrap_or(rest.len());
            u32::from_str_radix(&rest[..digits], 16).unwrap_or(0) as u16
        })
        .collect();
    numbers
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[vendor, product]| (vendor, product))
        .collect()
}

#[cfg(test)]
mod tests;
