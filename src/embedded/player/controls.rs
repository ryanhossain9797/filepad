use std::time::Duration;

use super::engine::{Command, State};
use crate::input::Input;
use crate::ui::layout::Layout;

pub const SEEK_STEP: f64 = 10.0;
const HELD_STEPS: [(Duration, f64); 3] = [
    (Duration::from_millis(1500), 120.0),
    (Duration::from_millis(1000), 60.0),
    (Duration::from_millis(500), 30.0),
];
pub const HIDE_AFTER: f64 = 3.0;
pub const BUTTONS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Volume,
    Tracks,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Ignore,
    Run(Command),
    Close,
    Open(Menu),
    ChooseTrack(usize),
    Volume(i8),
    Mute,
    Fullscreen,
}

pub struct Controls {
    pub visible: bool,
    pub button: usize,
    pub seek: bool,
    pub menu: Option<Menu>,
    pub selected: usize,
    pub follow: bool,
    pub held: Duration,
    last_activity: Option<f64>,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            visible: true,
            button: 0,
            seek: false,
            menu: None,
            selected: 0,
            follow: true,
            held: Duration::ZERO,
            last_activity: None,
        }
    }
}

impl Controls {
    pub fn touch(&mut self, now: f64) {
        self.last_activity = Some(now);
    }

    pub fn reveal(&mut self, now: f64) {
        if !self.visible {
            self.button = 0;
            self.seek = false;
            self.menu = None;
            self.selected = 0;
            self.follow = true;
        }
        self.visible = true;
        self.touch(now);
    }

    pub fn hide(&mut self) {
        self.visible = false;
        self.button = 0;
        self.seek = false;
        self.menu = None;
        self.selected = 0;
    }

    pub fn tick(&mut self, now: f64) -> Option<f64> {
        if !self.visible || self.menu == Some(Menu::Tracks) {
            return None;
        }
        let remaining = HIDE_AFTER - (now - *self.last_activity.get_or_insert(now));
        if remaining <= 0.0 {
            self.hide();
            None
        } else {
            Some(remaining)
        }
    }

    pub fn activate(&mut self) -> Action {
        match self.button {
            0 => Action::Run(Command::TogglePause),
            1 => Action::Open(Menu::Volume),
            2 => Action::Open(Menu::Tracks),
            3 => Action::Fullscreen,
            _ => {
                self.hide();
                Action::Ignore
            }
        }
    }

    pub(crate) fn handle(
        &mut self,
        input: Input,
        now: f64,
        state: State,
        tracks: &Layout,
    ) -> Action {
        if input == Input::Back {
            return if self.visible {
                self.hide();
                Action::Ignore
            } else {
                Action::Close
            };
        }
        self.tick(now);
        self.touch(now);
        self.follow = true;
        if input == Input::Menu {
            if self.visible {
                self.hide();
            } else {
                self.reveal(now);
            }
            return Action::Ignore;
        }
        if !self.visible {
            if input == Input::Confirm {
                if !state.paused {
                    self.reveal(now);
                }
                return Action::Run(Command::TogglePause);
            }
            if matches!(input, Input::Left | Input::Right | Input::Up | Input::Down) {
                self.reveal(now);
            }
            return Action::Ignore;
        }
        match self.menu {
            Some(Menu::Volume) => match input {
                Input::Up => Action::Volume(5),
                Input::Down => Action::Volume(-5),
                Input::Confirm => Action::Mute,
                _ => Action::Ignore,
            },
            Some(Menu::Tracks) => {
                let row = tracks.items(tracks.row(self.selected));
                match input {
                    Input::Up => self.selected = tracks.vertical(self.selected, false),
                    Input::Down => self.selected = tracks.vertical(self.selected, true),
                    Input::Left => self.selected = self.selected.saturating_sub(1).max(row.start),
                    Input::Right => self.selected = (self.selected + 1).min(row.end - 1),
                    Input::Confirm => return Action::ChooseTrack(self.selected),
                    _ => {}
                }
                Action::Ignore
            }
            None => {
                match input {
                    Input::Up => self.seek = true,
                    Input::Down => self.seek = false,
                    Input::Left | Input::Right if self.seek && state.seekable => {
                        let step = seek_step(self.held);
                        return Action::Run(Command::Seek(if input == Input::Left {
                            -step
                        } else {
                            step
                        }));
                    }
                    Input::Left if !self.seek => self.button = self.button.saturating_sub(1),
                    Input::Right if !self.seek => self.button = (self.button + 1).min(BUTTONS - 1),
                    Input::Confirm if self.seek => return Action::Run(Command::TogglePause),
                    Input::Confirm => return self.activate(),
                    _ => {}
                }
                Action::Ignore
            }
        }
    }
}

pub fn seek_step(held: Duration) -> f64 {
    HELD_STEPS
        .iter()
        .find(|(after, _)| held >= *after)
        .map_or(SEEK_STEP, |&(_, step)| step)
}

#[cfg(test)]
mod tests;
