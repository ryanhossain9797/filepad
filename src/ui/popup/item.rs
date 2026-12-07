use std::path::PathBuf;

use super::{COLS, FADE_SECONDS, Header, Outcome, draw_header, modal, option_grid};
use crate::input::Input;
use crate::ui::widgets::Icon;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ItemAction {
    Play,
    View,
    AddToSteam,
    AddToSidebar,
    Cut,
    Copy,
    Rename,
    Edit,
    MakeExecutable,
    Compress,
    Extract,
    Restore,
    Trash,
    Delete,
}

impl ItemAction {
    fn option(self) -> (Icon, &'static str) {
        match self {
            ItemAction::Play => (Icon::Play, "Play"),
            ItemAction::View => (Icon::View, "View"),
            ItemAction::AddToSteam => (Icon::Library, "Add to Steam"),
            ItemAction::AddToSidebar => (Icon::Bookmark, "Add to sidebar"),
            ItemAction::Cut => (Icon::Cut, "Cut"),
            ItemAction::Copy => (Icon::Copy, "Copy"),
            ItemAction::Rename => (Icon::Rename, "Rename"),
            ItemAction::Edit => (Icon::Edit, "Edit"),
            ItemAction::MakeExecutable => (Icon::MakeExecutable, "Make executable"),
            ItemAction::Compress => (Icon::Compress, "Compress"),
            ItemAction::Extract => (Icon::Extract, "Extract"),
            ItemAction::Restore => (Icon::Restore, "Restore"),
            ItemAction::Trash => (Icon::Trash, "Trash"),
            ItemAction::Delete => (Icon::Delete, "Delete"),
        }
    }

    fn needs_confirmation(self) -> bool {
        matches!(self, ItemAction::Trash | ItemAction::Delete)
    }

    fn prompt(self, count: usize) -> String {
        match (self, count) {
            (ItemAction::Delete, 1) => "Delete forever? This can't be undone.".to_owned(),
            (ItemAction::Delete, n) => format!("Delete {n} items forever? This can't be undone."),
            (_, 1) => "Move to Trash?".to_owned(),
            (_, n) => format!("Move {n} items to Trash?"),
        }
    }

    fn confirm_option(self) -> (Icon, &'static str) {
        match self {
            ItemAction::Delete => (Icon::Delete, "Delete forever"),
            _ => (Icon::Trash, "Move to Trash"),
        }
    }
}

const CANCEL: (Icon, &str) = (Icon::Back, "Cancel");

#[derive(Clone, Copy, Default)]
pub struct FileActions {
    pub archive: bool,
    pub playable: bool,
    pub viewable: bool,
    pub add_to_steam: bool,
    pub make_executable: bool,
}

#[derive(Clone, Copy)]
pub enum Applies {
    File(FileActions),
    Folder { add_to_sidebar: bool },
    Many { archives: bool },
    Trashed,
}

pub struct ItemPopup {
    pub targets: Vec<PathBuf>,
    actions: Vec<ItemAction>,
    selected: usize,
    confirming: Option<ItemAction>,
    confirm_selected: bool,
    follow_selection: bool,
    only_confirm: bool,
}

impl ItemPopup {
    #[cfg(test)]
    pub fn labels(&self) -> Vec<&'static str> {
        self.actions.iter().map(|a| a.option().1).collect()
    }

    #[cfg(test)]
    pub fn selected_label(&self) -> &'static str {
        self.actions[self.selected].option().1
    }

    pub fn new(targets: Vec<PathBuf>, applies: Applies) -> Self {
        if let Applies::Trashed = applies {
            return Self::with(targets, vec![ItemAction::Restore, ItemAction::Delete]);
        }
        let file = match applies {
            Applies::File(file) => Some(file),
            Applies::Folder { .. } | Applies::Many { .. } | Applies::Trashed => None,
        };
        let archives = match applies {
            Applies::File(file) => file.archive,
            Applies::Many { archives } => archives,
            Applies::Folder { .. } | Applies::Trashed => false,
        };
        let one = !matches!(applies, Applies::Many { .. });
        let add_to_sidebar = matches!(
            applies,
            Applies::Folder {
                add_to_sidebar: true
            }
        );
        let actions = [
            file.filter(|f| f.playable).map(|_| ItemAction::Play),
            file.filter(|f| f.viewable).map(|_| ItemAction::View),
            file.filter(|f| f.add_to_steam)
                .map(|_| ItemAction::AddToSteam),
            add_to_sidebar.then_some(ItemAction::AddToSidebar),
            Some(ItemAction::Cut),
            Some(ItemAction::Copy),
            one.then_some(ItemAction::Rename),
            file.map(|_| ItemAction::Edit),
            file.filter(|f| f.make_executable)
                .map(|_| ItemAction::MakeExecutable),
            Some(ItemAction::Compress),
            archives.then_some(ItemAction::Extract),
            Some(ItemAction::Trash),
            Some(ItemAction::Delete),
        ]
        .into_iter()
        .flatten()
        .collect();
        Self::with(targets, actions)
    }

    pub fn confirm(targets: Vec<PathBuf>, action: ItemAction) -> Self {
        Self {
            confirming: Some(action),
            only_confirm: true,
            ..Self::with(targets, vec![action])
        }
    }

    fn with(targets: Vec<PathBuf>, actions: Vec<ItemAction>) -> Self {
        Self {
            targets,
            actions,
            selected: 0,
            confirming: None,
            confirm_selected: false,
            follow_selection: true,
            only_confirm: false,
        }
    }

    fn choose(&mut self, action: ItemAction) -> Outcome<ItemAction> {
        self.follow_selection = true;
        if action.needs_confirmation() {
            self.confirming = Some(action);
            self.confirm_selected = false;
            Outcome::Stay
        } else {
            Outcome::Run(action)
        }
    }

    pub fn handle(&mut self, input: Input) -> Outcome<ItemAction> {
        self.follow_selection = true;
        let last = self.actions.len() - 1;
        match (self.confirming, input) {
            (_, Input::Menu) | (None, Input::Back) => return Outcome::Close,

            (None, Input::Left) => self.selected = self.selected.saturating_sub(1),
            (None, Input::Right) => self.selected = (self.selected + 1).min(last),
            (None, Input::Up) if self.selected >= COLS => self.selected -= COLS,
            (None, Input::Down) if self.selected / COLS < last / COLS => {
                self.selected = (self.selected + COLS).min(last);
            }
            (None, Input::Confirm) => return self.choose(self.actions[self.selected]),

            (Some(_), Input::Left) => self.confirm_selected = false,
            (Some(_), Input::Right) => self.confirm_selected = true,
            (Some(action), Input::Confirm) if self.confirm_selected => {
                return Outcome::Run(action);
            }
            (Some(_), Input::Confirm | Input::Back) if self.only_confirm => {
                return Outcome::Close;
            }
            (Some(_), Input::Confirm | Input::Back) => self.confirming = None,

            _ => {}
        }
        Outcome::Stay
    }

    pub fn show(&mut self, ctx: &egui::Context, header: &Header) -> Outcome<ItemAction> {
        let id = egui::Id::unique("item-popup");
        let confirming = self.confirming;
        let fade =
            ctx.animate_bool_with_time(id.with("confirm"), confirming.is_some(), FADE_SECONDS);
        let mut outcome = Outcome::Stay;

        let follow = std::mem::take(&mut self.follow_selection);
        let help = if confirming.is_some() {
            "A  Confirm    B  Back"
        } else {
            "A  Select    B  Close"
        };
        let backdrop_clicked = modal(ctx, id, help, |ui| {
            draw_header(ui, header);
            if let Some(action) = confirming {
                ui.set_opacity(fade);
                let color = match action {
                    ItemAction::Delete => ui.visuals().error_fg_color,
                    _ => ui.visuals().warn_fg_color,
                };
                let prompt = ui
                    .colored_label(color, action.prompt(self.targets.len()))
                    .rect;
                ui.add_space(6.0);
                let clicked = option_grid(
                    ui,
                    &[
                        (CANCEL, !self.confirm_selected, false),
                        (
                            action.confirm_option(),
                            self.confirm_selected,
                            action == ItemAction::Delete,
                        ),
                    ],
                    follow,
                    Some(prompt),
                );
                match clicked {
                    Some(0) if self.only_confirm => outcome = Outcome::Close,
                    Some(0) => {
                        self.confirming = None;
                        self.follow_selection = true;
                    }
                    Some(_) => outcome = Outcome::Run(action),
                    None => {}
                }
            } else {
                ui.set_opacity(1.0 - fade);
                let options: Vec<_> = self
                    .actions
                    .iter()
                    .enumerate()
                    .map(|(i, &a)| (a.option(), i == self.selected, a == ItemAction::Delete))
                    .collect();
                if let Some(i) = option_grid(ui, &options, follow, None) {
                    self.selected = i;
                    outcome = self.choose(self.actions[i]);
                }
            }
        });

        if backdrop_clicked {
            outcome = Outcome::Close;
        }
        outcome
    }
}

#[cfg(test)]
mod tests;
