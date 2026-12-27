use std::sync::mpsc::Receiver;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(target_os = "linux"),
    expect(
        dead_code,
        reason = "no gamepad backend reads pads on this platform yet"
    )
)]
pub enum PadButton {
    Up,
    Down,
    Left,
    Right,
    South,
    East,
    North,
    West,
    Start,
    RightStickUp,
    RightStickDown,
}

#[derive(Clone, Copy, Debug)]
pub struct PadEvent {
    pub button: PadButton,
    pub pressed: bool,
}

pub struct Gamepads {
    events: Receiver<PadEvent>,
}

impl Gamepads {
    pub fn from_channel(events: Receiver<PadEvent>) -> Self {
        Self { events }
    }

    pub fn poll(&self) -> impl Iterator<Item = PadEvent> + '_ {
        self.events.try_iter()
    }
}
