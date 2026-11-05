use egui::Context;

use std::path::PathBuf;

use super::{Filepad, Overlay};
use crate::embedded::{EmbeddedApp, NameApp};
use crate::files::entries::{Entry, Kind};
use crate::ui::popup::{ItemAction, ItemPopup};
use crate::ui::widgets::ActionIcon;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    NewFile,
    NewFolder,
    Terminal,
    Clipboard,
    RemoveDrive,
    EmptyTrash,
}

const ACTIONS: [Action; 5] = [
    Action::NewFile,
    Action::NewFolder,
    Action::Terminal,
    Action::Clipboard,
    Action::RemoveDrive,
];

pub(super) enum Tile<'a> {
    Entry(&'a Entry),
    Action(Action),
}

impl Filepad {
    fn parents(&self) -> usize {
        usize::from(self.entries.first().is_some_and(|e| e.kind == Kind::Parent))
    }

    fn actions(&self) -> &'static [Action] {
        if self.trash.is_some() {
            return &[Action::EmptyTrash];
        }
        let shown = if self.drive_here.is_some() { 5 } else { 4 };
        &ACTIONS[..shown]
    }

    pub(super) fn tile_count(&self) -> usize {
        self.entries.len() + self.actions().len()
    }

    pub(super) fn special_count(&self) -> usize {
        self.parents() + self.actions().len()
    }

    pub(super) fn tile(&self, index: usize) -> Option<Tile<'_>> {
        let (parents, actions) = (self.parents(), self.actions());
        if index < parents {
            self.entries.first().map(Tile::Entry)
        } else if index < parents + actions.len() {
            Some(Tile::Action(actions[index - parents]))
        } else {
            self.entries.get(index - actions.len()).map(Tile::Entry)
        }
    }

    pub(super) fn entry_at(&self, index: usize) -> Option<&Entry> {
        match self.tile(index) {
            Some(Tile::Entry(entry)) => Some(entry),
            _ => None,
        }
    }

    pub(super) fn tile_of_entry(&self, entry: usize) -> usize {
        if entry < self.parents() {
            entry
        } else {
            entry + self.actions().len()
        }
    }

    pub(super) fn first_action(&self) -> usize {
        self.parents()
    }

    pub(super) fn action_option(&self, action: Action) -> (ActionIcon, String, bool) {
        match action {
            Action::NewFile => (ActionIcon::NewFile, "New file".to_owned(), true),
            Action::NewFolder => (ActionIcon::NewFolder, "New folder".to_owned(), true),
            Action::Terminal => (ActionIcon::Terminal, "Terminal".to_owned(), true),
            Action::Clipboard => match &self.staged {
                Some(staged) => (staged.op.tile_icon(), staged.op.label().to_owned(), true),
                None => (ActionIcon::Paste, "Clipboard empty".to_owned(), false),
            },
            Action::RemoveDrive => (ActionIcon::Eject, "Remove safely".to_owned(), true),
            Action::EmptyTrash => (
                ActionIcon::EmptyTrash,
                "Empty trash".to_owned(),
                !self.entries.is_empty(),
            ),
        }
    }

    pub(super) fn action_detail(&self, action: Action) -> (String, String) {
        let detail = match action {
            Action::NewFile => "Create an empty file in this folder",
            Action::NewFolder => "Create a folder in this folder",
            Action::Terminal => "A shell in this folder. It keeps running when hidden",
            Action::EmptyTrash if self.entries.is_empty() => "The Trash is empty",
            Action::EmptyTrash => "Delete everything in the Trash forever",
            Action::Clipboard => match &self.staged {
                Some(staged) => return (staged.title(), staged.detail()),
                None => "Cut, Copy or Extract something to paste it here",
            },
            Action::RemoveDrive => {
                return match self.here_volume() {
                    Some(volume) if self.storage.is_releasing(&volume.id) => {
                        (volume.label.clone(), "Removing safely…".to_owned())
                    }
                    Some(volume) => (
                        format!("Remove {}", volume.label),
                        "Unmount it so it can be pulled out safely".to_owned(),
                    ),
                    None => (
                        "Remove safely".to_owned(),
                        "This drive isn't connected anymore".to_owned(),
                    ),
                };
            }
        };
        (self.action_option(action).1, detail.to_owned())
    }

    pub(super) fn run_action(&mut self, action: Action, ctx: &Context) {
        match action {
            Action::NewFile | Action::NewFolder if self.jobs.is_inside_pending(&self.cwd) => {
                self.show_info("Wait for the current job to finish before adding here");
            }
            Action::NewFile | Action::NewFolder => {
                self.leave_select_mode();
                let folder = action == Action::NewFolder;
                self.open_app(EmbeddedApp::Name(NameApp::create(self.cwd.clone(), folder)));
            }
            Action::Terminal => self.open_terminal(ctx),
            Action::Clipboard if self.staged.is_some() => {
                self.leave_select_mode();
                self.open_stage_popup();
            }
            Action::Clipboard => {
                self.show_info("Nothing to paste yet: Cut, Copy or Extract something first");
            }
            Action::EmptyTrash => {
                let everything: Vec<PathBuf> =
                    self.entries.iter().map(|e| e.path.clone()).collect();
                if everything.is_empty() {
                    self.show_info("The Trash is already empty");
                } else if let Some(busy) =
                    self.entries.iter().find(|e| self.jobs.is_pending(&e.path))
                {
                    self.show_info(format!("Still working on {}", busy.name));
                } else {
                    self.leave_select_mode();
                    let popup = ItemPopup::confirm(everything, ItemAction::Delete);
                    self.show_overlay(Overlay::Item(popup));
                }
            }
            Action::RemoveDrive => match self.here_volume().map(|volume| volume.id.clone()) {
                Some(id) => self.remove_safely(&id),
                None => self.show_info("This drive isn't connected anymore"),
            },
        }
    }
}
