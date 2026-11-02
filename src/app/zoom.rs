use egui::Ui;

use super::{Filepad, Overlay, Screen};
use crate::ui::popup::Outcome;
use crate::ui::scale::ZoomAction;

impl Filepad {
    pub(super) fn zoom_popup(&mut self, ui: &Ui) {
        let Screen::Browser(Overlay::Zoom(popup)) = &mut self.screen else {
            return;
        };
        let outcome = popup.show(ui.ctx(), self.scale.percent(), self.scale.display_name());
        self.on_zoom(outcome);
    }

    pub(super) fn on_zoom(&mut self, outcome: Outcome<ZoomAction>) {
        match outcome {
            Outcome::Stay => {}
            Outcome::Close => self.close_overlay(),
            Outcome::Run(action) => {
                if let Err(why) = self.scale.change(action, &mut self.settings) {
                    self.show_error(why);
                }
                self.scroll_to_sel = true;
                self.egui_ctx.request_repaint();
            }
        }
    }
}
