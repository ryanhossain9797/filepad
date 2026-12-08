use std::collections::VecDeque;

use egui::Ui;

use super::screenshot::Screenshot;
use super::script::{self, Step};
use crate::input::Input;

pub struct Tools {
    screenshot: Option<Screenshot>,
    script: VecDeque<Step>,
}

impl Tools {
    pub fn from_args() -> Self {
        Self {
            screenshot: Screenshot::from_args(),
            script: flag("--script")
                .map(|steps| script::parse(&steps))
                .unwrap_or_default(),
        }
    }

    pub fn inputs(&mut self, ui: &Ui, inputs: &mut Vec<Input>) {
        let ctx = ui.ctx();
        if self.script.is_empty() || ctx.cumulative_frame_nr() <= 5 || ctx.current_pass_index() != 0
        {
            return;
        }
        if let Some(step) = self.script.pop_front() {
            step.run(ctx, inputs);
        }
        ctx.request_repaint();
    }

    pub fn tick(&mut self, ctx: &egui::Context) {
        if !self.script.is_empty() {
            ctx.request_repaint();
            return;
        }
        if let Some(screenshot) = &mut self.screenshot {
            screenshot.tick(ctx);
        }
    }

    pub fn keeps_focus(&self) -> bool {
        self.screenshot.is_some()
    }
}

pub fn flag(name: &str) -> Option<String> {
    std::env::args().skip_while(|arg| arg != name).nth(1)
}
