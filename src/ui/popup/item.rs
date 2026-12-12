use std::path::PathBuf;

use super::{Choice, FADE_SECONDS, Header, Menu, Outcome, below, draw_header, modal};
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

const ORDER: [ItemAction; 13] = [
    ItemAction::Play,
    ItemAction::View,
    ItemAction::AddToSteam,
    ItemAction::AddToSidebar,
    ItemAction::Cut,
    ItemAction::Copy,
    ItemAction::Rename,
    ItemAction::Edit,
    ItemAction::MakeExecutable,
    ItemAction::Compress,
    ItemAction::Extract,
    ItemAction::Trash,
    ItemAction::Delete,
];

#[derive(Clone, Copy, Default)]
pub struct FileFacts {
    pub archive: bool,
    pub playable: bool,
    pub viewable: bool,
    pub add_to_steam: bool,
    pub make_executable: bool,
}

#[derive(Clone, Copy)]
pub enum Subject {
    File(FileFacts),
    Folder { in_sidebar: bool },
    Trashed,
}

impl ItemAction {
    pub fn label(self) -> &'static str {
        self.option().1
    }

    fn applies(self, subjects: &[Subject]) -> bool {
        let one = match subjects {
            [one] => Some(*one),
            _ => None,
        };
        let file = |rule: fn(FileFacts) -> bool| matches!(one, Some(Subject::File(f)) if rule(f));
        match self {
            ItemAction::Restore => false,
            ItemAction::Delete => true,
            ItemAction::Play => file(|f| f.playable),
            ItemAction::View => file(|f| f.viewable),
            ItemAction::AddToSteam => file(|f| f.add_to_steam),
            ItemAction::MakeExecutable => file(|f| f.make_executable),
            ItemAction::Edit => file(|_| true),
            ItemAction::AddToSidebar => {
                matches!(one, Some(Subject::Folder { in_sidebar: false }))
            }
            ItemAction::Rename => one.is_some(),
            ItemAction::Extract => subjects
                .iter()
                .all(|s| matches!(s, Subject::File(f) if f.archive)),
            ItemAction::Cut | ItemAction::Copy | ItemAction::Compress | ItemAction::Trash => true,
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
}

impl Choice for ItemAction {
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

    fn danger(self) -> bool {
        self == ItemAction::Delete
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pick {
    Action(ItemAction),
    EnableAll,
}

impl Choice for Pick {
    fn option(self) -> (Icon, &'static str) {
        match self {
            Pick::Action(action) => action.option(),
            Pick::EnableAll => (Icon::Unlock, "Enable all"),
        }
    }

    fn danger(self) -> bool {
        matches!(self, Pick::Action(action) if action.danger())
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Answer {
    Cancel,
    Confirm(ItemAction),
}

impl Choice for Answer {
    fn option(self) -> (Icon, &'static str) {
        match self {
            Answer::Cancel => (Icon::Back, "Cancel"),
            Answer::Confirm(ItemAction::Delete) => (Icon::Delete, "Delete forever"),
            Answer::Confirm(_) => (Icon::Trash, "Move to Trash"),
        }
    }

    fn danger(self) -> bool {
        self == Answer::Confirm(ItemAction::Delete)
    }
}

struct Confirming {
    action: ItemAction,
    menu: Menu<Answer>,
}

impl Confirming {
    fn new(action: ItemAction) -> Self {
        Self {
            action,
            menu: Menu::new(vec![Answer::Cancel, Answer::Confirm(action)]),
        }
    }
}

pub struct ItemPopup {
    pub targets: Vec<PathBuf>,
    menu: Menu<Pick>,
    confirming: Option<Confirming>,
    only_confirm: bool,
    fresh: bool,
}

impl ItemPopup {
    #[cfg(test)]
    pub fn labels(&self) -> Vec<&'static str> {
        self.menu.actions.iter().map(|a| a.option().1).collect()
    }

    #[cfg(test)]
    pub fn enabled_labels(&self) -> Vec<&'static str> {
        self.menu
            .actions
            .iter()
            .zip(&self.menu.enabled)
            .filter(|&(_, &on)| on)
            .map(|(a, _)| a.option().1)
            .collect()
    }

    #[cfg(test)]
    pub fn selected_label(&self) -> &'static str {
        self.menu.selected().option().1
    }

    pub fn new(targets: Vec<PathBuf>, subjects: &[Subject]) -> Self {
        if subjects.iter().all(|s| matches!(s, Subject::Trashed)) {
            let actions = vec![
                Pick::Action(ItemAction::Restore),
                Pick::Action(ItemAction::Delete),
            ];
            return Self::with(targets, Menu::new(actions));
        }
        let mut enabled: Vec<bool> = ORDER.iter().map(|a| a.applies(subjects)).collect();
        enabled.push(enabled.contains(&false));
        let mut actions: Vec<Pick> = ORDER.into_iter().map(Pick::Action).collect();
        actions.push(Pick::EnableAll);
        Self::with(targets, Menu::with(actions, enabled))
    }

    pub fn confirm(targets: Vec<PathBuf>, action: ItemAction) -> Self {
        Self {
            confirming: Some(Confirming::new(action)),
            only_confirm: true,
            ..Self::with(targets, Menu::new(vec![Pick::Action(action)]))
        }
    }

    fn with(targets: Vec<PathBuf>, menu: Menu<Pick>) -> Self {
        Self {
            targets,
            menu,
            confirming: None,
            only_confirm: false,
            fresh: true,
        }
    }

    fn choose(&mut self, pick: Pick) -> Outcome<ItemAction> {
        match pick {
            Pick::EnableAll => {
                self.menu.enabled.fill(true);
                self.menu.enabled[self.menu.selected] = false;
                Outcome::Stay
            }
            Pick::Action(action) if action.needs_confirmation() => {
                self.confirming = Some(Confirming::new(action));
                Outcome::Stay
            }
            Pick::Action(action) => Outcome::Run(action),
        }
    }

    fn answer(&mut self, answer: Answer) -> Outcome<ItemAction> {
        match answer {
            Answer::Confirm(action) => Outcome::Run(action),
            Answer::Cancel if self.only_confirm => Outcome::Close,
            Answer::Cancel => {
                self.confirming = None;
                self.menu.follow = true;
                Outcome::Stay
            }
        }
    }

    pub fn handle(&mut self, input: Input) -> Outcome<ItemAction> {
        match (&mut self.confirming, input) {
            (_, Input::Menu) | (None, Input::Back) => Outcome::Close,
            (Some(_), Input::Back) => self.answer(Answer::Cancel),
            (Some(confirming), input) => match confirming.menu.handle(input) {
                Some(answer) => self.answer(answer),
                None => Outcome::Stay,
            },
            (None, input) => match self.menu.handle(input) {
                Some(pick) => self.choose(pick),
                None => Outcome::Stay,
            },
        }
    }

    fn help(&self) -> &'static str {
        match self.menu.selected() {
            _ if self.confirming.is_some() => "A  Confirm    B  Back",
            _ if self.menu.selected_enabled() => "A  Select    B  Close",
            Pick::EnableAll => "Everything is enabled    B  Close",
            Pick::Action(_) => "Greyed out here. Enable all to try it anyway    B  Close",
        }
    }

    pub fn show(&mut self, ctx: &egui::Context, header: &Header) -> Outcome<ItemAction> {
        let id = egui::Id::unique("item-popup");
        let fade =
            ctx.animate_bool_with_time(id.with("confirm"), self.confirming.is_some(), FADE_SECONDS);
        let remembered = id.with(("cols", matches!(header, Header::Many(..))));
        if std::mem::take(&mut self.fresh)
            && let Some(cols) = ctx.data(|data| data.get_temp::<usize>(remembered))
        {
            self.menu.cols = cols;
        }
        let help = self.help();
        let count = self.targets.len();
        let cols = match &self.confirming {
            Some(confirming) => confirming.menu.cols,
            None => self.menu.cols,
        }
        .max(self.menu.cols);
        let mut outcome = Outcome::Stay;
        let backdrop_clicked = modal(ctx, id, help, cols, |ui, room| {
            let top = ui.cursor().top();
            draw_header(ui, header);
            if let Some(confirming) = &mut self.confirming {
                ui.set_opacity(fade);
                let color = match confirming.action {
                    ItemAction::Delete => ui.visuals().error_fg_color,
                    _ => ui.visuals().warn_fg_color,
                };
                let prompt = ui
                    .colored_label(color, confirming.action.prompt(count))
                    .rect;
                ui.add_space(6.0);
                let room = below(ui, top, room);
                if let Some(answer) = confirming.menu.show(ui, Some(prompt), room) {
                    outcome = self.answer(answer);
                }
            } else {
                ui.set_opacity(1.0 - fade);
                if let Some(pick) = self.menu.show(ui, None, below(ui, top, room)) {
                    outcome = self.choose(pick);
                }
            }
        });
        ctx.data_mut(|data| data.insert_temp(remembered, self.menu.cols));
        if backdrop_clicked {
            outcome = Outcome::Close;
        }
        outcome
    }
}

#[cfg(test)]
mod tests;
