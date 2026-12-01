use super::{Outcome, modal, option_grid};
use crate::input::Input;
use crate::ui::widgets::Icon;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderAction {
    Move,
    Rename,
    Remove,
}

impl FolderAction {
    fn option(self) -> (Icon, &'static str) {
        match self {
            FolderAction::Move => (Icon::Move, "Move"),
            FolderAction::Rename => (Icon::Rename, "Rename"),
            FolderAction::Remove => (Icon::Clear, "Remove from sidebar"),
        }
    }
}

const ACTIONS: [FolderAction; 3] = [
    FolderAction::Move,
    FolderAction::Rename,
    FolderAction::Remove,
];

pub struct FolderPopup {
    pub index: usize,
    selected: usize,
    follow_selection: bool,
}

impl FolderPopup {
    pub fn new(index: usize) -> Self {
        Self {
            index,
            selected: 0,
            follow_selection: true,
        }
    }

    pub fn handle(&mut self, input: Input) -> Outcome<FolderAction> {
        self.follow_selection = true;
        match input {
            Input::Back | Input::Menu => Outcome::Close,
            Input::Confirm => Outcome::Run(ACTIONS[self.selected]),
            Input::Left => {
                self.selected = self.selected.saturating_sub(1);
                Outcome::Stay
            }
            Input::Right => {
                self.selected = (self.selected + 1).min(ACTIONS.len() - 1);
                Outcome::Stay
            }
            _ => Outcome::Stay,
        }
    }

    pub fn show(
        &mut self,
        ctx: &egui::Context,
        label: &str,
        detail: &str,
    ) -> Outcome<FolderAction> {
        let mut outcome = Outcome::Stay;
        let follow = std::mem::take(&mut self.follow_selection);
        let closed = modal(
            ctx,
            egui::Id::unique("folder-popup"),
            "A  Select    B  Close",
            |ui| {
                ui.heading(label);
                ui.label(detail);
                ui.add_space(14.0);
                let options: Vec<_> = ACTIONS
                    .iter()
                    .enumerate()
                    .map(|(i, action)| (action.option(), self.selected == i, false))
                    .collect();
                if let Some(i) = option_grid(ui, &options, follow, None) {
                    self.selected = i;
                    outcome = Outcome::Run(ACTIONS[i]);
                }
            },
        );
        if closed { Outcome::Close } else { outcome }
    }
}
