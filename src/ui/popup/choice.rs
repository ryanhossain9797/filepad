use super::{COLS, Header, Outcome, draw_header, modal, option_grid};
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

pub trait Choice: Copy + 'static {
    fn option(self) -> (Icon, &'static str);
}

pub struct ChoicePopup<A: Choice> {
    actions: &'static [A],
    selected: usize,
    follow_selection: bool,
}

pub type StagePopup = ChoicePopup<StageAction>;

impl<A: Choice> ChoicePopup<A> {
    pub fn new(actions: &'static [A]) -> Self {
        Self {
            actions,
            selected: 0,
            follow_selection: true,
        }
    }

    pub fn handle(&mut self, input: Input) -> Outcome<A> {
        self.follow_selection = true;
        let last = self.actions.len() - 1;
        match input {
            Input::Back | Input::Menu => return Outcome::Close,
            Input::Left => self.selected = self.selected.saturating_sub(1),
            Input::Right => self.selected = (self.selected + 1).min(last),
            Input::Up if self.selected >= COLS => self.selected -= COLS,
            Input::Down if self.selected / COLS < last / COLS => {
                self.selected = (self.selected + COLS).min(last);
            }
            Input::Confirm => return Outcome::Run(self.actions[self.selected]),
            _ => {}
        }
        Outcome::Stay
    }

    pub fn show(&mut self, ctx: &egui::Context, header: &Header) -> Outcome<A> {
        let mut outcome = Outcome::Stay;
        let follow = std::mem::take(&mut self.follow_selection);
        let backdrop_clicked = modal(
            ctx,
            egui::Id::unique("choice-popup"),
            "A  Select    B  Close",
            |ui| {
                draw_header(ui, header);
                let options: Vec<_> = self
                    .actions
                    .iter()
                    .enumerate()
                    .map(|(i, action)| (action.option(), i == self.selected, false))
                    .collect();
                if let Some(i) = option_grid(ui, &options, follow, None) {
                    outcome = Outcome::Run(self.actions[i]);
                }
            },
        );
        if backdrop_clicked {
            outcome = Outcome::Close;
        }
        outcome
    }
}
