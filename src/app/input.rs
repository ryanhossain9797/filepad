use std::time::Instant;

use egui::Ui;

use super::{Filepad, Focus, Overlay, Screen};
use crate::embedded::EmbeddedApp;
use crate::files::entries::Kind;
use crate::input::Input;

impl Filepad {
    pub(super) fn collect_input(&mut self, ui: &Ui) -> Vec<Input> {
        let now = Instant::now();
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

    pub(super) fn run_job_control(&self, index: usize) {
        if index == 0 {
            self.jobs.cancel();
        } else {
            self.jobs.cancel_all();
        }
    }

    pub(super) fn apply(&mut self, input: Input, ui: &Ui) {
        self.landing = false;
        if matches!(self.screen, Screen::App(_)) {
            self.app_input(input, ui);
            return;
        }
        self.notice = None;
        match &mut self.screen {
            Screen::Browser(Overlay::Item(popup)) => {
                let outcome = popup.handle(input);
                self.on_popup(outcome);
                return;
            }
            Screen::Browser(Overlay::Stage(popup)) => {
                let outcome = popup.handle(input);
                self.on_stage_popup(outcome);
                return;
            }
            Screen::Browser(Overlay::Zoom(popup)) => {
                let outcome = popup.handle(input);
                self.on_zoom(outcome);
                return;
            }
            Screen::Browser(Overlay::Drive(popup)) => {
                let outcome = popup.handle(input);
                self.on_drive_popup(outcome);
                return;
            }
            Screen::Browser(Overlay::None) | Screen::App(_) => {}
        }
        let last_row = self.sidebar_rows() - 1;

        match (self.focus, input) {
            (Focus::Jobs, Input::Down | Input::Back) => self.focus = Focus::Grid,
            (Focus::Jobs, Input::Left) => self.job_sel = 0,
            (Focus::Jobs, Input::Right) => {
                self.job_sel = usize::from(self.jobs.queued() > 0);
            }
            (Focus::Jobs, Input::Confirm) => self.run_job_control(self.job_sel),
            (Focus::Jobs, _) => {}
            (Focus::Grid, Input::Left) if self.loading().is_some() => self.focus = Focus::Sidebar,
            (Focus::Grid, input) if self.loading().is_some() && input != Input::Back => {}
            (Focus::Grid, Input::Up)
                if self.jobs.is_busy() && self.layout().row(self.grid_sel) == 0 =>
            {
                self.focus = Focus::Jobs;
                self.job_sel = 0;
            }
            (Focus::Grid, Input::Menu) => self.open_popup(),
            (_, Input::Back) if self.select_mode => self.leave_select_mode(),
            (_, Input::Back) => self.go_up(),

            (Focus::Sidebar, Input::Up) => {
                self.sidebar_sel = self.sidebar_sel.checked_sub(1).unwrap_or(last_row);
            }
            (Focus::Sidebar, Input::Down) => {
                self.sidebar_sel = if self.sidebar_sel == last_row {
                    0
                } else {
                    self.sidebar_sel + 1
                };
            }
            (Focus::Sidebar, Input::Right) => {
                self.focus = Focus::Grid;
                self.scroll_to_sel = true;
            }
            (Focus::Sidebar, Input::Confirm) => self.run_sidebar(self.sidebar_sel, ui.ctx()),
            (Focus::Sidebar, Input::Menu) => self.open_drive_popup(self.sidebar_sel),

            (Focus::Grid, Input::Left) if self.layout().column(self.grid_sel) == 0 => {
                self.focus = Focus::Sidebar;
            }
            (Focus::Grid, Input::Left) => self.select(self.grid_sel - 1),
            (Focus::Grid, Input::Right) => self.select(self.grid_sel + 1),
            (Focus::Grid, Input::Up | Input::Down) => {
                self.select(self.layout().vertical(self.grid_sel, input == Input::Down));
            }
            (Focus::Grid, Input::Confirm) => {
                if !self.select_mode
                    && self
                        .entry_at(self.grid_sel)
                        .is_some_and(|entry| entry.kind == Kind::File)
                {
                    self.open_popup();
                } else {
                    self.activate(self.grid_sel, ui.ctx());
                }
            }

            _ => {}
        }
    }
}
