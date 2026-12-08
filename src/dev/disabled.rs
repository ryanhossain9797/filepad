#![allow(clippy::unused_self, clippy::needless_pass_by_ref_mut)]

use egui::Ui;

use crate::input::Input;

pub struct Tools;

impl Tools {
    pub fn from_args() -> Self {
        Self
    }

    pub fn inputs(&mut self, _ui: &Ui, _inputs: &mut Vec<Input>) {}

    pub fn tick(&mut self, _ctx: &egui::Context) {}

    pub fn keeps_focus(&self) -> bool {
        false
    }
}
