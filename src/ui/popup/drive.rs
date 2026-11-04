use super::{Outcome, modal, option_grid};
use crate::input::Input;
use crate::ui::widgets::Icon;

pub struct DrivePopup {
    pub id: String,
    follow_selection: bool,
}

impl DrivePopup {
    pub fn new(id: String) -> Self {
        Self {
            id,
            follow_selection: true,
        }
    }

    pub fn handle(&mut self, input: Input) -> Outcome<()> {
        self.follow_selection = true;
        match input {
            Input::Back | Input::Menu => Outcome::Close,
            Input::Confirm => Outcome::Run(()),
            _ => Outcome::Stay,
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, label: &str, detail: &str) -> Outcome<()> {
        let mut outcome = Outcome::Stay;
        let follow = std::mem::take(&mut self.follow_selection);
        let closed = modal(
            ctx,
            egui::Id::unique("drive-popup"),
            "A  Select    B  Close",
            |ui| {
                ui.heading(label);
                ui.label(detail);
                ui.add_space(14.0);
                let options = [((Icon::Eject, "Remove safely"), true, false)];
                if option_grid(ui, &options, follow, None).is_some() {
                    outcome = Outcome::Run(());
                }
            },
        );
        if closed { Outcome::Close } else { outcome }
    }
}
