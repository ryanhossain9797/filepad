use super::{Outcome, modal, option_grid};
use crate::input::Input;
use crate::ui::scale::ZoomAction;
use crate::ui::widgets::Icon;

pub struct ZoomPopup {
    selected: usize,
    follow_selection: bool,
}

const ACTIONS: [ZoomAction; 3] = [ZoomAction::Out, ZoomAction::Reset, ZoomAction::In];

impl ZoomPopup {
    pub fn new() -> Self {
        Self {
            selected: 1,
            follow_selection: true,
        }
    }

    pub fn handle(&mut self, input: Input) -> Outcome<ZoomAction> {
        self.follow_selection = true;
        match input {
            Input::Back | Input::Menu => Outcome::Close,
            Input::Confirm => Outcome::Run(ACTIONS[self.selected]),
            Input::Left => {
                self.selected = self.selected.saturating_sub(1);
                Outcome::Stay
            }
            Input::Right => {
                self.selected = (self.selected + 1).min(2);
                Outcome::Stay
            }
            _ => Outcome::Stay,
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        percent: u16,
        display: &str,
    ) -> Outcome<ZoomAction> {
        let mut outcome = Outcome::Stay;
        let follow = std::mem::take(&mut self.follow_selection);
        let closed = modal(
            ctx,
            egui::Id::unique("zoom-popup"),
            "A  Apply    B  Close",
            |ui| {
                ui.heading(format!("Zoom {percent}%"));
                ui.label(display);
                ui.add_space(14.0);
                let options = [
                    ((Icon::ZoomOut, "−"), self.selected == 0, false),
                    ((Icon::ZoomReset, "100%"), self.selected == 1, false),
                    ((Icon::ZoomIn, "+"), self.selected == 2, false),
                ];
                if let Some(i) = option_grid(ui, &options, follow, None) {
                    self.selected = i;
                    outcome = Outcome::Run(ACTIONS[i]);
                }
            },
        );
        if closed { Outcome::Close } else { outcome }
    }
}
