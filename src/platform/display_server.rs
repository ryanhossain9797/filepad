use std::ffi::OsString;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DisplayServer {
    Wayland,
    X11,
    X11ForSteamInput,
    Unnamed,
}

impl DisplayServer {
    pub fn from_env() -> Self {
        Self::choose(
            super::var_os("WAYLAND_DISPLAY").as_ref(),
            super::var_os("DISPLAY").as_ref(),
            super::steam::input_on(),
            super::var_os("GAMESCOPE_WAYLAND_DISPLAY").as_ref(),
        )
    }

    fn choose(
        wayland: Option<&OsString>,
        x11: Option<&OsString>,
        steam_input: bool,
        gamescope: Option<&OsString>,
    ) -> Self {
        match (is_set(wayland), is_set(x11)) {
            (true, true) if steam_input && !is_set(gamescope) => Self::X11ForSteamInput,
            (true, _) => Self::Wayland,
            (false, true) => Self::X11,
            (false, false) => Self::Unnamed,
        }
    }

    pub fn label(self) -> &'static str {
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

fn is_set(value: Option<&OsString>) -> bool {
    value.is_some_and(|value| !value.is_empty())
}

#[cfg(test)]
mod tests;
