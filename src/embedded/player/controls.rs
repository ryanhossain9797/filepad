use std::time::Duration;

use super::engine::{Command, State};
use crate::input::Input;
use crate::ui::autohide::AutoHide;
use crate::ui::layout::Layout;

pub const SEEK_STEP: f64 = 10.0;
const HELD_STEPS: [(Duration, f64); 3] = [
    (Duration::from_millis(1500), 120.0),
    (Duration::from_millis(1000), 60.0),
    (Duration::from_millis(500), 30.0),
];
pub const BUTTONS: usize = 5;
pub const SYNC_BUTTONS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Menu {
    Volume,
    Tracks,
    Sync,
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
    Delay(f64),
    ResetDelay,
}

pub struct Controls {
    pub bar: AutoHide,
    pub button: usize,
    pub seek: bool,
    pub menu: Option<Menu>,
    pub selected: usize,
    pub follow: bool,
    pub held: Duration,
    pub sync_focus: usize,
}

impl Default for Controls {
    fn default() -> Self {
        Self {
            bar: AutoHide::default(),
            button: 0,
            seek: false,
            menu: None,
            selected: 0,
            follow: true,
            held: Duration::ZERO,
            sync_focus: 0,
        }
    }
}

impl Controls {
    pub fn touch(&mut self, now: f64) {
        self.bar.touch(now);
    }

    pub fn reveal(&mut self, now: f64) {
        if !self.bar.visible {
            self.button = 0;
            self.seek = false;
            self.menu = None;
            self.selected = 0;
            self.follow = true;
        }
        self.bar.show(now);
    }

    pub fn hide(&mut self) {
        self.bar.hide();
        self.button = 0;
        self.seek = false;
        self.menu = None;
        self.selected = 0;
    }

    pub fn tick(&mut self, now: f64) -> Option<f64> {
        if !self.bar.visible || matches!(self.menu, Some(Menu::Tracks | Menu::Sync)) {
            return None;
        }
        let remaining = self.bar.tick(now);
        if remaining.is_none() {
            self.hide();
        }
        remaining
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
        if input == Input::Back && self.menu == Some(Menu::Sync) {
            self.menu = None;
            return Action::Ignore;
        }
        if input == Input::Back {
            return if self.bar.visible {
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
            if self.bar.visible {
                self.hide();
            } else {
                self.reveal(now);
            }
            return Action::Ignore;
        }
        if !self.bar.visible {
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
            Some(Menu::Sync) => match (input, self.sync_focus) {
                (Input::Up, _) => {
                    self.sync_focus = 0;
                    Action::Ignore
                }
                (Input::Down, 0) => {
                    self.sync_focus = 2;
                    Action::Ignore
                }
                (Input::Left, 0) => Action::Delay(-0.1),
                (Input::Right, 0) => Action::Delay(0.1),
                (Input::Left, focus) => {
                    self.sync_focus = focus.saturating_sub(1).max(1);
                    Action::Ignore
                }
                (Input::Right, focus) => {
                    self.sync_focus = (focus + 1).min(SYNC_BUTTONS);
                    Action::Ignore
                }
                (Input::Confirm, focus) => self.press_sync(focus),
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

impl Controls {
    pub fn press_sync(&mut self, focus: usize) -> Action {
        self.sync_focus = focus;
        match focus {
            1 => Action::Delay(-0.1),
            3 => Action::Delay(0.1),
            2 | 4 => Action::ResetDelay,
            5 => {
                self.menu = None;
                Action::Ignore
            }
            _ => Action::Ignore,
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
