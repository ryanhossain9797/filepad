use super::{Choice, Header, Menu, Outcome, below, draw_header, modal};
use crate::files::ops::Conflict;
use crate::input::Input;
use crate::ui::widgets::Icon;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StageAction {
    Paste(Conflict),
    Extract(Conflict),
    Clear,
}

impl Choice for StageAction {
    fn option(self) -> (Icon, &'static str) {
        match self {
            StageAction::Paste(Conflict::Overwrite) => (Icon::PasteOver, "Paste (overwrite)"),
            StageAction::Paste(Conflict::Fail) => (Icon::Paste, "Paste"),
            StageAction::Paste(Conflict::Rename) => (Icon::Rename, "Paste (rename)"),
            StageAction::Extract(Conflict::Overwrite) => (Icon::ExtractOver, "Extract (overwrite)"),
            StageAction::Extract(Conflict::Fail) => (Icon::Extract, "Extract"),
            StageAction::Extract(Conflict::Rename) => (Icon::Rename, "Extract (rename)"),
            StageAction::Clear => (Icon::Clear, "Clear"),
        }
    }
}

pub struct StagePopup {
    menu: Menu<StageAction>,
}

impl StagePopup {
    pub fn new(actions: &[StageAction]) -> Self {
        Self {
            menu: Menu::new(actions.to_vec()),
        }
    }

    pub fn handle(&mut self, input: Input) -> Outcome<StageAction> {
        match input {
            Input::Back | Input::Menu => Outcome::Close,
            input => self.menu.handle(input).map_or(Outcome::Stay, Outcome::Run),
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, header: &Header) -> Outcome<StageAction> {
        let mut outcome = Outcome::Stay;
        let backdrop_clicked = modal(
            ctx,
            egui::Id::unique("stage-popup"),
            "A  Select    B  Close",
            self.menu.cols,
            |ui, room| {
                let top = ui.cursor().top();
                draw_header(ui, header);
                if let Some(action) = self.menu.show(ui, None, below(ui, top, room)) {
                    outcome = Outcome::Run(action);
                }
            },
        );
        if backdrop_clicked {
            outcome = Outcome::Close;
        }
        outcome
    }
}
