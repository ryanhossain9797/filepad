use std::time::Instant;

use egui::Ui;

use super::browser::GridAction;
use super::{Filepad, Focus, Overlay, Screen};
use crate::embedded::EmbeddedApp;
use crate::input::Input;

impl Filepad {
    pub(super) fn collect_input(&mut self, ui: &Ui) -> Vec<Input> {
        let now = Instant::now();
        self.input.focus(ui.ctx().input(|i| i.focused));
        self.input.repeat_confirm = self.keyboard_repeats();
        for event in self.gamepads.poll() {
            self.input.pad(event.button, event.pressed, now);
        }
        let (mut inputs, wake) = self.input.take(now);
        let held = self.input.held(now);
        if let Some(EmbeddedApp::Player(player)) = self.app_mut() {
            player.hold(held);
        }
        if let Some(wake) = wake {
            ui.ctx()
                .request_repaint_after(wake.saturating_duration_since(now));
        }

        self.dev.inputs(ui, &mut inputs);
        inputs
    }

    pub(super) fn apply(&mut self, input: Input, ui: &Ui) {
        self.landing = false;
        if matches!(self.screen, Screen::App(_)) {
            self.app_input(input, ui);
            return;
        }
        self.notice = None;
        match &mut self.screen {
            Screen::Browser(Overlay::Item(menu)) => {
                let outcome = menu.popup.handle(input);
                self.on_popup(outcome);
                return;
            }
            Screen::Browser(Overlay::Stage(popup)) => {
                let outcome = popup.handle(input);
                self.on_stage_popup(outcome);
                return;
            }
            Screen::Browser(Overlay::Drive { popup, .. }) => {
                let outcome = popup.handle(input);
                self.on_drive_popup(outcome);
                return;
            }
            Screen::Browser(Overlay::Folder { popup, .. }) => {
                let outcome = popup.handle(input);
                self.on_folder_popup(outcome);
                return;
            }
            Screen::Browser(Overlay::Message(message)) => {
                let outcome = message.popup.handle(input);
                self.on_message(outcome);
                return;
            }
            Screen::Browser(Overlay::Working(_)) => {
                self.working_input(input);
                return;
            }
            Screen::Browser(Overlay::None) | Screen::App(_) => {}
        }
        if self.moving.is_some() {
            self.move_input(input);
            return;
        }

        match (self.focus, input) {
            (Focus::Grid, Input::Left)
                if self.opening() || self.layout().column(self.grid_sel) == 0 =>
            {
                self.grid_action(GridAction::ToSidebar);
            }
            (Focus::Grid, Input::Menu) => self.grid_action(GridAction::Menu),
            (Focus::Sidebar, Input::Back) if self.more => self.leave_more(),
            (_, Input::Back) if self.select_mode => self.leave_select_mode(),
            (_, Input::Back) => self.go_up(),

            (Focus::Sidebar, input) => self.sidebar_input(input, ui.ctx()),

            (Focus::Grid, Input::Left) => self.grid_action(GridAction::Select(self.grid_sel - 1)),
            (Focus::Grid, Input::Right) => {
                self.grid_action(GridAction::Select(self.grid_sel + 1));
            }
            (Focus::Grid, Input::Up | Input::Down) => {
                let below = self.layout().vertical(self.grid_sel, input == Input::Down);
                self.grid_action(GridAction::Select(below));
            }
            (Focus::Grid, Input::Confirm) => self.grid_action(GridAction::Activate(self.grid_sel)),

            _ => {}
        }
    }

    pub(super) fn grid_takes(&self, action: GridAction) -> bool {
        matches!(self.screen, Screen::Browser(Overlay::None))
            && self.moving.is_none()
            && self.browser.allows(action)
    }

    pub(super) fn grid_action(&mut self, action: GridAction) {
        if !self.grid_takes(action) {
            return;
        }
        match action {
            GridAction::Select(index) => self.select(index),
            GridAction::Activate(index) => self.activate(index),
            GridAction::Menu => self.open_popup(),
            GridAction::ToSidebar => self.focus = Focus::Sidebar,
        }
    }
}
