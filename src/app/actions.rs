use egui::Context;

use super::Filepad;
use crate::embedded::{EmbeddedApp, NameApp};
use crate::files::entries::{Entry, Kind};
use crate::ui::widgets::ActionIcon;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Action {
    NewFile,
    NewFolder,
    Terminal,
    Clipboard,
}

const ACTIONS: [Action; 4] = [
    Action::NewFile,
    Action::NewFolder,
    Action::Terminal,
    Action::Clipboard,
];

pub(super) enum Tile<'a> {
    Entry(&'a Entry),
    Action(Action),
}

impl Filepad {
    fn parents(&self) -> usize {
        usize::from(self.entries.first().is_some_and(|e| e.kind == Kind::Parent))
    }

    pub(super) fn tile_count(&self) -> usize {
        self.entries.len() + ACTIONS.len()
    }

    pub(super) fn special_count(&self) -> usize {
        self.parents() + ACTIONS.len()
    }

    pub(super) fn tile(&self, index: usize) -> Option<Tile<'_>> {
        let parents = self.parents();
        if index < parents {
            self.entries.first().map(Tile::Entry)
        } else if index < parents + ACTIONS.len() {
            Some(Tile::Action(ACTIONS[index - parents]))
        } else {
            self.entries.get(index - ACTIONS.len()).map(Tile::Entry)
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
            entry + ACTIONS.len()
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
        }
    }

    pub(super) fn action_detail(&self, action: Action) -> (String, String) {
        let detail = match action {
            Action::NewFile => "Create an empty file in this folder",
            Action::NewFolder => "Create a folder in this folder",
            Action::Terminal => "A shell in this folder. It keeps running when hidden",
            Action::Clipboard => match &self.staged {
                Some(staged) => return (staged.title(), staged.detail()),
                None => "Cut, Copy or Extract something to paste it here",
            },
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
        }
    }
}
