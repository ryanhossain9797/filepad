use super::{Choice, Menu, Outcome, below, modal};
use crate::input::Input;
use crate::ui::widgets::Icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderAction {
    Move,
    Rename,
    Remove,
}

impl Choice for FolderAction {
    fn option(self) -> (Icon, &'static str) {
        match self {
            FolderAction::Move => (Icon::Move, "Move"),
            FolderAction::Rename => (Icon::Rename, "Rename"),
            FolderAction::Remove => (Icon::Clear, "Remove from sidebar"),
        }
    }
}

pub struct FolderPopup {
    pub index: usize,
    menu: Menu<FolderAction>,
}

impl FolderPopup {
    pub fn new(index: usize) -> Self {
        Self {
            index,
            menu: Menu::new(vec![
                FolderAction::Move,
                FolderAction::Rename,
                FolderAction::Remove,
            ]),
        }
    }

    pub fn handle(&mut self, input: Input) -> Outcome<FolderAction> {
        match input {
            Input::Back | Input::Menu => Outcome::Close,
            input => self.menu.handle(input).map_or(Outcome::Stay, Outcome::Run),
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        label: &str,
        detail: &str,
    ) -> Outcome<FolderAction> {
        let mut outcome = Outcome::Stay;
        let closed = modal(
            ctx,
            egui::Id::unique("folder-popup"),
            "A  Select    B  Close",
            self.menu.cols,
            |ui, room| {
                let top = ui.cursor().top();
                ui.heading(label);
                ui.label(detail);
                ui.add_space(14.0);
                if let Some(action) = self.menu.show(ui, None, below(ui, top, room)) {
                    outcome = Outcome::Run(action);
                }
            },
        );
        if closed { Outcome::Close } else { outcome }
    }
}
