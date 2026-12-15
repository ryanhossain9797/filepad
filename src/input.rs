pub mod gamepad;

use std::time::{Duration, Instant};

use self::gamepad::PadButton;

const REPEAT_DELAY: Duration = Duration::from_millis(400);
const REPEAT_INTERVAL: Duration = Duration::from_millis(110);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Back,
    Menu,
    ScrollUp,
    ScrollDown,
}

#[derive(Clone, Copy)]
enum Binding {
    Repeat(Input),
    Press(Input),
}

fn pad_binding(button: PadButton) -> Option<Binding> {
    Some(match button {
        PadButton::Up => Binding::Repeat(Input::Up),
        PadButton::Down => Binding::Repeat(Input::Down),
        PadButton::Left => Binding::Repeat(Input::Left),
        PadButton::Right => Binding::Repeat(Input::Right),
        PadButton::South => Binding::Press(Input::Confirm),
        PadButton::East => Binding::Press(Input::Back),
        PadButton::Start => Binding::Press(Input::Menu),
        PadButton::RightStickUp => Binding::Repeat(Input::ScrollUp),
        PadButton::RightStickDown => Binding::Repeat(Input::ScrollDown),
        PadButton::North | PadButton::West => return None,
    })
}

struct Repeat {
    button: PadButton,
    input: Input,
    next: Instant,
    since: Instant,
}

#[derive(Default)]
pub struct Mapper {
    repeating: Option<Repeat>,
    ready: Vec<Input>,
    pub repeat_confirm: bool,
    seen_focus: bool,
    away: bool,
}

impl Mapper {
    pub fn focus(&mut self, focused: bool) {
        self.seen_focus |= focused;
        self.away = self.seen_focus && !focused;
        if self.away {
            self.repeating = None;
            self.ready.clear();
        }
    }

    pub fn pad(&mut self, button: PadButton, pressed: bool, now: Instant) {
        if self.away {
            return;
        }
        let Some(binding) = pad_binding(button) else {
            return;
        };
        let binding = match binding {
            Binding::Press(Input::Confirm) if self.repeat_confirm => {
                Binding::Repeat(Input::Confirm)
            }
            other => other,
        };
        if !pressed {
            if self
                .repeating
                .as_ref()
                .is_some_and(|repeat| repeat.button == button)
            {
                self.repeating = None;
            }
            return;
        }
        if self
            .repeating
            .as_ref()
            .is_some_and(|repeat| repeat.input == Input::Confirm && repeat.button != button)
        {
            self.repeating = None;
        }
        match binding {
            Binding::Repeat(input) => {
                self.ready.push(input);
                self.repeating = Some(Repeat {
                    button,
                    input,
                    next: now + REPEAT_DELAY,
                    since: now,
                });
            }
            Binding::Press(input) => self.ready.push(input),
        }
    }

    pub fn take(&mut self, now: Instant) -> (Vec<Input>, Option<Instant>) {
        if !self.repeat_confirm
            && self
                .repeating
                .as_ref()
                .is_some_and(|repeat| repeat.input == Input::Confirm)
        {
            self.repeating = None;
        }
        if let Some(repeat) = &mut self.repeating
            && now >= repeat.next
        {
            self.ready.push(repeat.input);
            repeat.next = now + REPEAT_INTERVAL;
        }
        let wake = self.repeating.as_ref().map(|repeat| repeat.next);
        (std::mem::take(&mut self.ready), wake)
    }

    pub fn held(&self, now: Instant) -> Duration {
        self.repeating.as_ref().map_or(Duration::ZERO, |repeat| {
            now.saturating_duration_since(repeat.since)
        })
    }
}

#[cfg(test)]
mod tests;
